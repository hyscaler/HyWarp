// SPDX-License-Identifier: AGPL-3.0-or-later

//! Logins, sessions and the signed-in user's own settings (docs/API.md).

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hywarp_db::{NewSession, User};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ApiError, App, Authed, Body, ClientIp, Ready, SignedIn, cookies, session_until};

/// Failed logins allowed per client address per window.
const LOGIN_TRIES_PER_IP: usize = 20;
/// Failed logins allowed per account per window.
const LOGIN_TRIES_PER_EMAIL: usize = 5;
/// Failed logins of an address or an account in the window after which a
/// login must carry a CAPTCHA token, when a CAPTCHA is configured
/// (ADR 0020).
pub(crate) const LOGIN_CAPTCHA_AFTER: usize = 3;
/// Wrong TOTP codes allowed per pending session per window.
const TOTP_TRIES: usize = 5;
/// Sign-ups allowed per client address per window.
const SIGN_UPS_PER_IP: usize = 5;
/// How long a password-checked login may wait for its TOTP code.
const MFA_PENDING_SECONDS: i64 = 300;

const WRONG_LOGIN: &str = "Wrong email or password.";

/// A user as the API shows it.
pub(crate) fn user_json(user: &User) -> Value {
    json!({
        "id": user.id,
        "email": user.email,
        "name": user.name,
        "role": user.role.as_str(),
        "totp_enabled": user.totp_enabled,
        "disabled": user.disabled,
        "created_at": user.created_at,
        "updated_at": user.updated_at,
        "created_by": user.created_by,
        "updated_by": user.updated_by,
        "email_verified_at": user.email_verified_at,
        "last_login_at": user.last_login_at,
    })
}

/// The session answer. `totp_required`: the policy wants two-factor
/// sign-in turned on before anything else.
fn session_json(app: &App, user: &User, csrf_token: &str) -> Value {
    json!({
        "user": user_json(user),
        "csrf_token": csrf_token,
        "totp_required": app.inner.runtime.totp_policy.requires(user),
    })
}

/// Checks a password off the async runtime: Argon2 is deliberately slow.
pub(crate) async fn password_matches(hash: String, password: String) -> bool {
    tokio::task::spawn_blocking(move || hywarp_auth::verify_password(&hash, &password))
        .await
        .unwrap_or(false)
}

fn session_cookie(
    ready: &Ready,
    token: &str,
    max_age: i64,
) -> (header::HeaderName, axum::http::HeaderValue) {
    let secure = ready.config.server.public_url.is_https();
    let max_age = u64::try_from(max_age).unwrap_or(0);
    (
        header::SET_COOKIE,
        cookies::set(cookies::SESSION, token, "/", "Lax", max_age, secure),
    )
}

#[derive(Deserialize)]
pub(crate) struct Login {
    email: String,
    password: String,
    captcha_token: Option<String>,
}

/// The CAPTCHA of a login (ADR 0020). A first sign-in is never asked for
/// one: only an address or an account with `LOGIN_CAPTCHA_AFTER` failed
/// logins in the window is. A challenge that is not passed counts against
/// the address like a failed login, so the provider cannot be called
/// without end.
async fn login_challenge(
    app: &App,
    ready: &Ready,
    token: Option<&str>,
    ip: &str,
    (ip_key, email_key): (&str, &str),
) -> Result<(), ApiError> {
    let Some(captcha) = &ready.config.captcha else {
        return Ok(());
    };
    let now = app.now();
    let failures = {
        let limiter = app.inner.limiter.lock().await;
        limiter
            .count(ip_key, now)
            .max(limiter.count(email_key, now))
    };
    if failures < LOGIN_CAPTCHA_AFTER {
        return Ok(());
    }
    let checked = crate::captcha::check(app, captcha, token, ip).await;
    if checked.is_err() {
        app.inner.limiter.lock().await.fail(ip_key, now);
    }
    checked
}

/// `POST /api/v1/auth/login`.
pub(crate) async fn login(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Body(body): Body<Login>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let now = app.now();
    let email = body.email.trim().to_lowercase();
    let (ip_key, email_key) = (format!("login-ip:{ip}"), format!("login-email:{email}"));
    {
        let limiter = app.inner.limiter.lock().await;
        limiter
            .check(&ip_key, LOGIN_TRIES_PER_IP, now)
            .and_then(|()| limiter.check(&email_key, LOGIN_TRIES_PER_EMAIL, now))
            .map_err(ApiError::too_many)?;
    }
    let token = body.captcha_token.as_deref();
    login_challenge(&app, &ready, token, &ip, (&ip_key, &email_key)).await?;
    let found = ready.db.credentials_by_email(&email).await?;
    // Unknown users are checked against a dummy hash, so the answer takes
    // the same time and does not reveal which emails exist.
    let hash = found
        .as_ref()
        .map_or(hywarp_auth::DUMMY_HASH.to_string(), |c| {
            c.password_hash.clone()
        });
    let matches = password_matches(hash, body.password).await;
    let Some(credentials) = found.filter(|c| matches && !c.user.disabled) else {
        {
            let mut limiter = app.inner.limiter.lock().await;
            limiter.fail(&ip_key, now);
            limiter.fail(&email_key, now);
        }
        crate::audit::record(&ready, now, None, "login.failed", Some(&email), &ip).await;
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, WRONG_LOGIN));
    };
    app.inner.limiter.lock().await.clear(&email_key);
    let user = credentials.user;
    if user.email_verified_at.is_none() {
        return Err(ApiError::forbidden(
            "Confirm your email first: follow the link we sent you.",
        ));
    }
    let pending = user.totp_enabled;
    let (cookie, csrf_token) = start_session(&app, &ready, &user, pending, &ip, &headers).await?;
    if pending {
        return Ok(([cookie], Json(json!({"mfa_required": true}))).into_response());
    }
    ready.db.record_login(user.id, now).await?;
    crate::audit::record(&ready, now, Some(&user), "login", None, &ip).await;
    tracing::info!(user_id = user.id, "login");
    let user = User {
        last_login_at: Some(now),
        ..user
    };
    Ok(([cookie], Json(session_json(&app, &user, &csrf_token))).into_response())
}

/// A new session for `user`: its cookie and CSRF token. `pending` waits
/// for the TOTP code.
pub(crate) async fn start_session(
    app: &App,
    ready: &Ready,
    user: &User,
    pending: bool,
    ip: &str,
    headers: &HeaderMap,
) -> Result<((header::HeaderName, axum::http::HeaderValue), String), ApiError> {
    let now = app.now();
    let (token, csrf_token) = app.tokens()?;
    let max_age = if pending {
        MFA_PENDING_SECONDS
    } else {
        session_until(ready, now, now) - now
    };
    let user_agent: String = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .chars()
        .take(256)
        .collect();
    ready
        .db
        .create_session(&NewSession {
            token_hash: &hywarp_auth::token_hash(&token),
            user_id: user.id,
            csrf_token: &csrf_token,
            mfa_pending: pending,
            now,
            expires_at: now + max_age,
            ip,
            user_agent: &user_agent,
        })
        .await?;
    Ok((session_cookie(ready, &token, max_age), csrf_token))
}

#[derive(Deserialize)]
pub(crate) struct SignUp {
    name: String,
    email: String,
    password: String,
    organization_name: Option<String>,
    organization_slug: Option<String>,
    invitation: Option<String>,
    captcha_token: Option<String>,
}

/// `POST /api/v1/auth/sign-up`: a new member account, signed in, with an
/// organization of their own or the membership an invitation gives
/// (docs/adr/0012-organization-details.md). Every attempt counts against
/// the address, so accounts cannot be made in bulk.
pub(crate) async fn sign_up(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Body(body): Body<SignUp>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let now = app.now();
    let key = format!("sign-up-ip:{ip}");
    {
        let mut limiter = app.inner.limiter.lock().await;
        limiter
            .check(&key, SIGN_UPS_PER_IP, now)
            .map_err(ApiError::too_many)?;
        limiter.fail(&key, now);
    }
    let mut errors = hywarp_setup::FieldErrors::new();
    let answers = hywarp_setup::check_admin(&body.name, &body.email, &body.password)
        .map_err(|err| errors.extend(err))
        .ok();
    let organization = body
        .organization_name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .and_then(|name| {
            crate::organizations::check_new(
                name,
                body.organization_slug.as_deref(),
                "organization_name",
                "organization_slug",
            )
            .map_err(|err| errors.extend(err))
            .ok()
        });
    let Some(answers) = answers.filter(|_| errors.is_empty()) else {
        return Err(ApiError::invalid(errors));
    };
    // Before any lookup, hash or email. An invitation is no substitute:
    // a member could invite addresses of their own (ADR 0020).
    crate::captcha::guard(&app, &ready, body.captcha_token.as_deref(), &ip).await?;
    let invitation = match body.invitation.as_deref() {
        Some(token) => Some(crate::organizations::pending(&ready, token, now).await?),
        None => None,
    };
    if invitation
        .as_ref()
        .is_some_and(|invitation| invitation.email != answers.email)
    {
        return Err(ApiError::field(
            "email",
            "Use the email address the invitation was sent to.",
        ));
    }
    if let Some(organization) = &organization {
        crate::organizations::slug_free(&ready, organization).await?;
    }
    let password_hash = app.hash(body.password).await?;
    let new = hywarp_db::NewUser {
        email: &answers.email,
        name: &answers.name,
        role: hywarp_db::Role::Member,
        password_hash: &password_hash,
        change: hywarp_db::Change { at: now, by: None },
        email_verified: true,
    };
    // An invitation's link reached the email: it needs no confirmation.
    if let Some(mail) = ready.config.mail.clone().filter(|_| invitation.is_none()) {
        return crate::email::sign_up(&app, &ready, mail, &new, organization.as_ref(), &ip).await;
    }
    let created = ready
        .db
        .create_user_joining(
            &new,
            organization
                .as_ref()
                .map(crate::organizations::Checked::organization)
                .as_ref(),
            invitation.as_ref(),
        )
        .await;
    let user = match created {
        Ok(user) => user,
        Err(hywarp_db::DbError::Conflict) => {
            crate::organizations::blame_slug(&ready, &answers.email, organization.as_ref()).await?;
            return Err(ApiError::conflict(
                "That email already has an account. Sign in instead.",
            ));
        }
        Err(err) => return Err(err.into()),
    };
    let (cookie, csrf_token) = start_session(&app, &ready, &user, false, &ip, &headers).await?;
    ready.db.record_login(user.id, now).await?;
    crate::audit::record(&ready, now, Some(&user), "sign_up", None, &ip).await;
    crate::organizations::record_sign_up(&ready, now, &user, invitation.as_ref(), &ip).await?;
    tracing::info!(user_id = user.id, "signed up");
    let user = User {
        last_login_at: Some(now),
        ..user
    };
    Ok((
        StatusCode::CREATED,
        [cookie],
        Json(session_json(&app, &user, &csrf_token)),
    )
        .into_response())
}

#[derive(Deserialize)]
pub(crate) struct Code {
    code: String,
}

/// `POST /api/v1/auth/login/totp`: the second step of a login.
pub(crate) async fn login_totp(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Body(body): Body<Code>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let now = app.now();
    let token = cookies::get(&headers, cookies::SESSION).ok_or_else(ApiError::unauthorized)?;
    let token_hash = hywarp_auth::token_hash(token);
    let session = ready
        .db
        .session(&token_hash, now)
        .await?
        .filter(|s| s.mfa_pending)
        .ok_or_else(ApiError::unauthorized)?;
    let key = format!("totp:{token_hash}");
    app.inner
        .limiter
        .lock()
        .await
        .check(&key, TOTP_TRIES, now)
        .map_err(ApiError::too_many)?;
    let credentials = ready
        .db
        .credentials(session.user_id)
        .await?
        .filter(|c| !c.user.disabled)
        .ok_or_else(ApiError::unauthorized)?;
    let accepted = match totp_step(&credentials, &body.code, now) {
        Some(step) => ready.db.use_totp_step(credentials.user.id, step).await?,
        None => false,
    };
    if !accepted {
        app.inner.limiter.lock().await.fail(&key, now);
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "That code is not correct. Try the next one.",
        ));
    }
    app.inner.limiter.lock().await.clear(&key);
    ready
        .db
        .refresh_session(
            &token_hash,
            now,
            session_until(&ready, session.created_at, now),
        )
        .await?;
    ready.db.record_login(credentials.user.id, now).await?;
    let user = Some(&credentials.user);
    crate::audit::record(&ready, now, user, "login", None, &ip).await;
    tracing::info!(user_id = credentials.user.id, "login with TOTP");
    let max_age = session_until(&ready, session.created_at, now) - now;
    let cookie = session_cookie(&ready, token, max_age);
    let user = User {
        last_login_at: Some(now),
        ..credentials.user
    };
    Ok((
        [cookie],
        Json(session_json(&app, &user, &session.csrf_token)),
    )
        .into_response())
}

/// The TOTP step `code` matches for this user, if any.
fn totp_step(credentials: &hywarp_db::Credentials, code: &str, now: i64) -> Option<i64> {
    let secret = credentials
        .totp_secret
        .as_deref()
        .and_then(hywarp_auth::totp::decode_secret)?;
    let last = credentials
        .totp_last_step
        .and_then(|s| u64::try_from(s).ok());
    hywarp_auth::totp::verify(&secret, code, u64::try_from(now).ok()?, last)
        .and_then(|s| i64::try_from(s).ok())
}

/// `GET /api/v1/auth/session`.
pub(crate) async fn session(
    State(app): State<App>,
    SignedIn(authed, session): SignedIn,
) -> Response {
    Json(session_json(&app, &authed.user, &session.csrf_token)).into_response()
}

/// `POST /api/v1/auth/logout`.
pub(crate) async fn logout(SignedIn(authed, session): SignedIn) -> Result<Response, ApiError> {
    authed.ready.db.delete_session(&session.token_hash).await?;
    let user = Some(&authed.user);
    crate::audit::record(
        &authed.ready,
        authed.now,
        user,
        "logout",
        None,
        &authed.ip.0,
    )
    .await;
    let cookie = session_cookie(&authed.ready, "", 0);
    Ok(([cookie], StatusCode::NO_CONTENT).into_response())
}

#[derive(Deserialize)]
pub(crate) struct UpdateMe {
    name: String,
}

/// `PATCH /api/v1/me`.
pub(crate) async fn update_me(
    authed: Authed,
    Body(body): Body<UpdateMe>,
) -> Result<Response, ApiError> {
    let name = hywarp_setup::check_name(&body.name).map_err(|err| ApiError::field("name", err))?;
    let patch = hywarp_db::UserPatch {
        name: Some(&name),
        ..hywarp_db::UserPatch::default()
    };
    let user = authed
        .ready
        .db
        .update_user(authed.user.id, &patch, &authed.change())
        .await?;
    // The user exists: the session was just checked against it.
    Ok(Json(user.as_ref().map_or(Value::Null, user_json)).into_response())
}

#[derive(Deserialize)]
pub(crate) struct ChangePassword {
    current_password: String,
    new_password: String,
}

async fn current_hash(authed: &Authed) -> Result<hywarp_db::Credentials, ApiError> {
    authed
        .ready
        .db
        .credentials(authed.user.id)
        .await?
        .ok_or_else(ApiError::unauthorized)
}

/// `POST /api/v1/me/password`: also ends every other session of the user.
pub(crate) async fn change_password(
    State(app): State<App>,
    authed: Authed,
    Body(body): Body<ChangePassword>,
) -> Result<Response, ApiError> {
    hywarp_auth::check_password_policy(&body.new_password)
        .map_err(|err| ApiError::field("new_password", err))?;
    let credentials = current_hash(&authed).await?;
    if !password_matches(credentials.password_hash, body.current_password).await {
        return Err(ApiError::field(
            "current_password",
            "The current password is not correct.",
        ));
    }
    let hashed = app.hash(body.new_password).await?;
    let db = &authed.ready.db;
    db.set_password(authed.user.id, &hashed, &authed.change())
        .await?;
    // With an API token there is no session to keep: every one ends.
    let current = authed.session.as_ref().map(|s| s.token_hash.as_str());
    db.delete_user_sessions(authed.user.id, current).await?;
    let user = Some(&authed.user);
    let ip = &authed.ip.0;
    crate::audit::record(
        &authed.ready,
        authed.now,
        user,
        "password.changed",
        None,
        ip,
    )
    .await;
    tracing::info!(user_id = authed.user.id, "password changed");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/v1/me/totp/setup`: a new secret, stored but not enabled.
pub(crate) async fn totp_setup(
    State(app): State<App>,
    SignedIn(authed, _): SignedIn,
) -> Result<Response, ApiError> {
    if authed.user.totp_enabled {
        return Err(ApiError::conflict(
            "Two-factor sign-in is already on. Turn it off first.",
        ));
    }
    let secret = app.random::<20>()?;
    let encoded = hywarp_auth::totp::encode_secret(&secret);
    authed
        .ready
        .db
        .set_totp(authed.user.id, Some(&encoded), false, &authed.change())
        .await?;
    let url = hywarp_auth::totp::url(crate::APP_NAME, &authed.user.email, &secret);
    Ok(Json(json!({"secret": encoded, "otpauth_url": url})).into_response())
}

/// `POST /api/v1/me/totp/enable`: proves the app has the secret.
pub(crate) async fn totp_enable(
    SignedIn(authed, _): SignedIn,
    Body(body): Body<Code>,
) -> Result<Response, ApiError> {
    let credentials = current_hash(&authed).await?;
    let step = totp_step(&credentials, &body.code, authed.now)
        .ok_or_else(|| ApiError::field("code", "That code is not correct. Try the next one."))?;
    let db = &authed.ready.db;
    let secret = credentials.totp_secret.as_deref();
    db.set_totp(authed.user.id, secret, true, &authed.change())
        .await?;
    db.use_totp_step(authed.user.id, step).await?;
    let user = Some(&authed.user);
    let ip = &authed.ip.0;
    crate::audit::record(&authed.ready, authed.now, user, "totp.enabled", None, ip).await;
    tracing::info!(user_id = authed.user.id, "TOTP enabled");
    Ok(Json(user_json(&User {
        totp_enabled: true,
        ..authed.user
    }))
    .into_response())
}

#[derive(Deserialize)]
pub(crate) struct Disable {
    password: String,
}

/// `POST /api/v1/me/totp/disable`: needs the password.
pub(crate) async fn totp_disable(
    State(app): State<App>,
    authed: Authed,
    Body(body): Body<Disable>,
) -> Result<Response, ApiError> {
    if app.inner.runtime.totp_policy.covers(&authed.user) {
        return Err(ApiError::forbidden(
            "Two-factor sign-in is required for your account.",
        ));
    }
    let credentials = current_hash(&authed).await?;
    if !password_matches(credentials.password_hash, body.password).await {
        return Err(ApiError::field("password", "The password is not correct."));
    }
    authed
        .ready
        .db
        .set_totp(authed.user.id, None, false, &authed.change())
        .await?;
    let user = Some(&authed.user);
    let ip = &authed.ip.0;
    crate::audit::record(&authed.ready, authed.now, user, "totp.disabled", None, ip).await;
    tracing::info!(user_id = authed.user.id, "TOTP disabled");
    Ok(Json(user_json(&User {
        totp_enabled: false,
        ..authed.user
    }))
    .into_response())
}
