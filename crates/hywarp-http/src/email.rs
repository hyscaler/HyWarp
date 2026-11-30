// SPDX-License-Identifier: AGPL-3.0-or-later

//! Email over SMTP (`SMTP_URL`, `SMTP_FROM`): password resets and, for
//! self sign-ups, email confirmation (docs/API.md). Links carry a one-time
//! token whose SHA-256 is stored; answers never tell whether an email has
//! an account. Messages are plain text, sent in the background so the
//! answer takes the same time either way.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use hywarp_config::Mail;
use hywarp_db::Change;
use lettre::message::Mailbox;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use serde::Deserialize;
use serde_json::json;

use crate::{ApiError, App, Body, ClientIp, Ready};

/// How long a password reset link works.
const RESET_SECONDS: i64 = 3600;
/// How long an email confirmation link works.
const VERIFY_SECONDS: i64 = 2 * 86_400;
/// Reset requests per address per window, whatever they ask for.
const FORGOT_PER_IP: usize = 10;
/// Reset requests per email per window.
const FORGOT_PER_EMAIL: usize = 3;

pub(crate) const BAD_LINK: &str = "This link is invalid, used or expired. Ask for a new one.";

fn fail(err: impl std::fmt::Display) -> String {
    err.to_string()
}

/// Sends one plain-text email.
pub(crate) async fn send(mail: &Mail, to: &str, subject: &str, body: String) -> Result<(), String> {
    let from = mail.from.parse::<Mailbox>().map_err(fail);
    let to = to.parse::<Mailbox>().map_err(fail);
    let message = from.and_then(|from| {
        to.and_then(|to| {
            Message::builder()
                .from(from)
                .to(to)
                .subject(subject)
                .body(body)
                .map_err(fail)
        })
    });
    let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(mail.url.expose())
        .map(|builder| builder.build())
        .map_err(fail);
    match (message, transport) {
        (Ok(message), Ok(transport)) => transport.send(message).await.map(drop).map_err(fail),
        (Err(err), _) | (_, Err(err)) => Err(err),
    }
}

/// Sends in the background; a failure is logged.
pub(crate) fn send_later(mail: Mail, to: String, subject: &'static str, body: String) {
    tokio::spawn(async move {
        if let Err(err) = send(&mail, &to, subject, body).await {
            tracing::warn!(%err, subject, "email not sent");
        }
    });
}

/// A new link token for `purpose`, stored; answers the token itself.
async fn link_token(
    app: &App,
    ready: &Ready,
    user_id: i64,
    purpose: &str,
    seconds: i64,
) -> Result<String, ApiError> {
    let token = hywarp_auth::encode_token(&app.random::<32>()?);
    let now = app.now();
    ready
        .db
        .create_email_token(
            &hywarp_auth::token_hash(&token),
            user_id,
            purpose,
            now,
            now + seconds,
        )
        .await?;
    Ok(token)
}

#[derive(Deserialize)]
pub(crate) struct Forgot {
    email: String,
    captcha_token: Option<String>,
}

/// `POST /api/v1/auth/password/forgot`: `202` whether or not the email has
/// an account; an account that has gets a reset link.
pub(crate) async fn forgot(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Body(body): Body<Forgot>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let mail = ready.config.mail.clone().ok_or_else(ApiError::not_found)?;
    let now = app.now();
    let email = body.email.trim().to_lowercase();
    let (ip_key, email_key) = (format!("forgot-ip:{ip}"), format!("forgot-email:{email}"));
    {
        let mut limiter = app.inner.limiter.lock().await;
        limiter
            .check(&ip_key, FORGOT_PER_IP, now)
            .and_then(|()| limiter.check(&email_key, FORGOT_PER_EMAIL, now))
            .map_err(ApiError::too_many)?;
        limiter.fail(&ip_key, now);
    }
    // Before the lookup and the email. A refused request counts against
    // its address only, never against the email it named.
    crate::captcha::guard(&app, &ready, body.captcha_token.as_deref(), &ip).await?;
    app.inner.limiter.lock().await.fail(&email_key, now);
    let found = ready.db.credentials_by_email(&email).await?;
    if let Some(credentials) = found.filter(|c| !c.user.disabled) {
        let token = link_token(&app, &ready, credentials.user.id, "reset", RESET_SECONDS).await?;
        let public_url = ready.config.server.public_url.as_str();
        let body = format!(
            "Someone, hopefully you, asked to reset the password of your {app_name} account.\n\n\
             Choose a new password here within an hour:\n\n\
             {public_url}/reset-password?token={token}\n\n\
             If it was not you, ignore this email: your password stays as it is.\n",
            app_name = crate::APP_NAME,
        );
        send_later(mail, email, "Reset your password", body);
    }
    Ok(StatusCode::ACCEPTED.into_response())
}

#[derive(Deserialize)]
pub(crate) struct Reset {
    token: String,
    password: String,
}

/// `POST /api/v1/auth/password/reset`: sets the password a reset link was
/// for, confirms the email (the link reached it) and ends every session.
pub(crate) async fn reset(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Body(body): Body<Reset>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    hywarp_auth::check_password_policy(&body.password)
        .map_err(|err| ApiError::field("password", err))?;
    let now = app.now();
    let user_id = ready
        .db
        .use_email_token(&hywarp_auth::token_hash(&body.token), "reset", now)
        .await?
        .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, BAD_LINK))?;
    let hashed = app.hash(body.password).await?;
    let change = Change { at: now, by: None };
    ready.db.set_password(user_id, &hashed, &change).await?;
    ready.db.set_email_verified(user_id, now).await?;
    ready.db.delete_user_sessions(user_id, None).await?;
    let target = format!("user:{user_id}");
    crate::audit::record(&ready, now, None, "password.reset", Some(&target), &ip).await;
    tracing::info!(user_id, "password reset by email");
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
pub(crate) struct Verify {
    token: String,
}

/// `POST /api/v1/auth/verify`: confirms the email a confirmation link was
/// for; the user then signs in.
pub(crate) async fn verify(
    State(app): State<App>,
    Body(body): Body<Verify>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let now = app.now();
    let user_id = ready
        .db
        .use_email_token(&hywarp_auth::token_hash(&body.token), "verify", now)
        .await?
        .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, BAD_LINK))?;
    ready.db.set_email_verified(user_id, now).await?;
    tracing::info!(user_id, "email confirmed");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// A sign-up that must confirm its email: `202` whether the email was free
/// or taken, so the answer never tells which; a taken email gets a note
/// instead of a link.
pub(crate) async fn sign_up(
    app: &App,
    ready: &Ready,
    mail: Mail,
    new: &hywarp_db::NewUser<'_>,
    organization: Option<&crate::organizations::Checked>,
    ip: &str,
) -> Result<Response, ApiError> {
    let created = ready
        .db
        .create_user_joining(
            &hywarp_db::NewUser {
                email_verified: false,
                ..new.clone()
            },
            organization
                .map(crate::organizations::Checked::organization)
                .as_ref(),
            None,
        )
        .await;
    let public_url = ready.config.server.public_url.as_str();
    let app_name = crate::APP_NAME;
    match created {
        Ok(user) => {
            let token = link_token(app, ready, user.id, "verify", VERIFY_SECONDS).await?;
            let body = format!(
                "Welcome to {app_name}. Confirm your email to finish signing up:\n\n\
                 {public_url}/verify-email?token={token}\n\n\
                 The link works for two days. If you did not sign up, ignore this email.\n"
            );
            crate::organizations::record_sign_up(ready, new.change.at, &user, None, ip).await?;
            tracing::info!(user_id = user.id, "signed up, confirmation sent");
            send_later(mail, user.email, "Confirm your email", body);
        }
        Err(hywarp_db::DbError::Conflict) => {
            crate::organizations::blame_slug(ready, new.email, organization).await?;
            let body = format!(
                "Someone, hopefully you, tried to sign up to {app_name} with this email, \
                 which already has an account.\n\n\
                 Sign in at {public_url}/sign-in, or reset your password at \
                 {public_url}/forgot-password.\n"
            );
            send_later(
                mail,
                new.email.to_string(),
                "You already have an account",
                body,
            );
        }
        Err(err) => return Err(err.into()),
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({"verification_required": true})),
    )
        .into_response())
}
