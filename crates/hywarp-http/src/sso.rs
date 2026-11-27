// SPDX-License-Identifier: AGPL-3.0-or-later

//! Single sign-on with an OpenID Connect provider (docs/API.md, ADR 0010):
//! the authorization code flow with PKCE, a state and a nonce. The ID token
//! comes straight from the provider's token endpoint over TLS, so its
//! claims are checked (issuer, audience, expiry, nonce) without its
//! signature (OIDC Core 3.1.3.7). A sign-in matches an account by its
//! verified email; `OIDC_CREATE_USERS` lets a first sign-in create a
//! member. A user with TOTP still enters a code.

use std::time::Duration;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use http_body_util::{BodyExt, Full, Limited};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use hywarp_config::Sso;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{ApiError, App, ClientIp, Ready};

/// How long a sign-in may take at the provider.
const PENDING_SECONDS: i64 = 600;
/// How long the provider may take to answer.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The largest answer read from the provider.
const MAX_BODY: usize = 1 << 20;
/// Where a signed-in user lands without another target.
const HOME: &str = "/dashboard";

/// A sign-in under way at the provider.
#[derive(Debug)]
pub(crate) struct Pending {
    verifier: String,
    nonce: String,
    redirect: String,
    token_endpoint: String,
    expires_at: i64,
}

fn fail(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn client() -> Client<hyper_rustls::HttpsConnector<HttpConnector>, Full<Bytes>> {
    let https = hyper_rustls::HttpsConnectorBuilder::new()
        .with_webpki_roots()
        .https_or_http()
        .enable_http1()
        .build();
    Client::builder(TokioExecutor::new()).build(https)
}

/// Sends a request to the provider and reads its JSON answer.
async fn fetch(request: Request<Full<Bytes>>) -> Result<Value, String> {
    let response = tokio::time::timeout(TIMEOUT, client().request(request))
        .await
        .map_err(fail)
        .and_then(|answer| answer.map_err(fail))?;
    if !response.status().is_success() {
        return Err(format!("the provider answered {}", response.status()));
    }
    let bytes = Limited::new(response.into_body(), MAX_BODY)
        .collect()
        .await
        .map_err(fail)?
        .to_bytes();
    serde_json::from_slice(&bytes).map_err(fail)
}

fn get(url: &str) -> Result<Request<Full<Bytes>>, String> {
    Request::builder()
        .uri(url)
        .header(header::ACCEPT, "application/json")
        .body(Full::default())
        .map_err(fail)
}

/// The provider's endpoints, from its discovery document. They must use
/// the issuer's scheme: HTTPS outside tests.
async fn endpoints(sso: &Sso) -> Result<(String, String), String> {
    let document = fetch(get(&format!(
        "{}/.well-known/openid-configuration",
        sso.issuer
    ))?)
    .await?;
    let text = |key: &str| {
        document
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let scheme = sso.issuer.split("://").next().unwrap_or_default();
    match (
        text("issuer"),
        text("authorization_endpoint"),
        text("token_endpoint"),
    ) {
        (Some(issuer), Some(authorize), Some(token))
            if issuer.trim_end_matches('/') == sso.issuer
                && authorize.starts_with(&format!("{scheme}://"))
                && token.starts_with(&format!("{scheme}://")) =>
        {
            Ok((authorize, token))
        }
        _ => Err("the discovery document does not match the issuer".into()),
    }
}

fn redirect_uri(ready: &Ready) -> String {
    format!(
        "{}/api/v1/auth/sso/callback",
        ready.config.server.public_url.as_str()
    )
}

/// A local path to land on, never another site.
fn local_target(target: Option<&str>) -> String {
    target
        .filter(|t| t.starts_with('/') && !t.starts_with("//") && !t.contains('\\'))
        .unwrap_or(HOME)
        .to_string()
}

fn see_other(location: &str) -> Response {
    (
        StatusCode::SEE_OTHER,
        [(header::LOCATION, location.to_string())],
    )
        .into_response()
}

/// `GET /api/v1/auth/sso`: whether single sign-on is on, and its button.
pub(crate) async fn status(State(app): State<App>) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let answer = match &ready.config.sso {
        Some(sso) => json!({"enabled": true, "name": sso.name}),
        None => json!({"enabled": false}),
    };
    Ok(Json(answer).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Start {
    redirect: Option<String>,
}

/// `GET /api/v1/auth/sso/start`: off to the provider.
pub(crate) async fn start(
    State(app): State<App>,
    Query(query): Query<Start>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let sso = ready.config.sso.clone().ok_or_else(ApiError::not_found)?;
    let (authorize, token_endpoint) = endpoints(&sso).await.map_err(|err| {
        tracing::warn!(%err, "single sign-on provider unavailable");
        ApiError::new(
            StatusCode::BAD_GATEWAY,
            "The sign-on provider does not answer. Try again later.",
        )
    })?;
    let bytes = app.random::<96>()?;
    let (state, rest) = bytes.split_at(32);
    let (nonce, verifier) = rest.split_at(32);
    let (state, nonce, verifier) = (
        hywarp_auth::encode_token(state),
        hywarp_auth::encode_token(nonce),
        hywarp_auth::encode_token(verifier),
    );
    let now = app.now();
    let params = serde_urlencoded::to_string([
        ("response_type", "code"),
        ("client_id", sso.client_id.as_str()),
        ("redirect_uri", redirect_uri(&ready).as_str()),
        ("scope", "openid email profile"),
        ("state", state.as_str()),
        ("nonce", nonce.as_str()),
        (
            "code_challenge",
            hywarp_auth::pkce_challenge(&verifier).as_str(),
        ),
        ("code_challenge_method", "S256"),
    ])
    .unwrap_or_default();
    let mut pending = app.inner.sso_pending.lock().await;
    pending.retain(|_, p| p.expires_at > now);
    pending.insert(
        state,
        Pending {
            verifier,
            nonce,
            redirect: local_target(query.redirect.as_deref()),
            token_endpoint,
            expires_at: now + PENDING_SECONDS,
        },
    );
    Ok(see_other(&format!("{authorize}?{params}")))
}

#[derive(Deserialize)]
pub(crate) struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// `GET /api/v1/auth/sso/callback`: back from the provider. Anything that
/// goes wrong lands on the sign-in page with a short code, never details.
pub(crate) async fn callback(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let sso = ready.config.sso.clone().ok_or_else(ApiError::not_found)?;
    let pending = match &query.state {
        Some(state) => app.inner.sso_pending.lock().await.remove(state),
        None => None,
    };
    match sign_in(&app, &ready, &sso, query, pending, &ip, &headers).await {
        Ok(response) => Ok(response),
        Err(code) => Ok(see_other(&format!("/sign-in?sso_error={code}"))),
    }
}

/// The ID token's claims, checked: issuer, audience, expiry and nonce.
fn checked_claims(sso: &Sso, answer: &Value, nonce: &str, now: i64) -> Result<Value, String> {
    let claims = answer
        .get("id_token")
        .and_then(Value::as_str)
        .and_then(hywarp_auth::jwt_claims)
        .ok_or("no readable id_token")?;
    let claim = |key: &str| claims.get(key).cloned().unwrap_or(Value::Null);
    let audience = claim("aud");
    let for_us = audience.as_str() == Some(sso.client_id.as_str())
        || audience.as_array().is_some_and(|all| {
            all.iter()
                .any(|a| a.as_str() == Some(sso.client_id.as_str()))
        });
    let fresh = claim("exp").as_i64().is_some_and(|exp| exp > now);
    let iss = claim("iss");
    let issuer = iss.as_str().map(|iss| iss.trim_end_matches('/'));
    if issuer != Some(sso.issuer.as_str())
        || !for_us
        || !fresh
        || claim("nonce").as_str() != Some(nonce)
    {
        return Err("the ID token is not for this sign-in".into());
    }
    Ok(claims)
}

async fn sign_in(
    app: &App,
    ready: &Ready,
    sso: &Sso,
    query: Callback,
    pending: Option<Pending>,
    ip: &str,
    headers: &HeaderMap,
) -> Result<Response, &'static str> {
    if query.error.is_some() {
        return Err("cancelled");
    }
    let now = app.now();
    let pending = pending.filter(|p| p.expires_at > now).ok_or("expired")?;
    let code = query.code.ok_or("failed")?;
    let form = serde_urlencoded::to_string([
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect_uri(ready).as_str()),
        ("client_id", sso.client_id.as_str()),
        ("client_secret", sso.client_secret.expose()),
        ("code_verifier", pending.verifier.as_str()),
    ])
    .unwrap_or_default();
    let request = Request::builder()
        .method(Method::POST)
        .uri(&pending.token_endpoint)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(Full::new(Bytes::from(form)))
        .map_err(fail);
    let claims = match request {
        Ok(request) => fetch(request).await,
        Err(err) => Err(err),
    }
    .and_then(|answer| checked_claims(sso, &answer, &pending.nonce, now))
    .map_err(|err| {
        tracing::warn!(%err, "single sign-on failed");
        "failed"
    })?;
    let claim = |key: &str| claims.get(key).cloned().unwrap_or(Value::Null);
    let email = claim("email").as_str().map(|e| e.trim().to_lowercase());
    let verified = matches!(claim("email_verified"), Value::Bool(true))
        || claim("email_verified").as_str() == Some("true");
    let email = email.filter(|_| verified).ok_or("unverified")?;
    let user = account(ready, sso, &claims, &email, now).await?;
    let pending_mfa = user.totp_enabled;
    let (cookie, _) = crate::auth::start_session(app, ready, &user, pending_mfa, ip, headers)
        .await
        .map_err(|_| "failed")?;
    let target = if pending_mfa {
        let redirect = serde_urlencoded::to_string([("redirect", pending.redirect.as_str())])
            .unwrap_or_default();
        format!("/otp?{redirect}")
    } else {
        ready
            .db
            .record_login(user.id, now)
            .await
            .map_err(|_| "failed")?;
        crate::audit::record(ready, now, Some(&user), "login.sso", None, ip).await;
        tracing::info!(user_id = user.id, "login with single sign-on");
        pending.redirect
    };
    let mut response = see_other(&target);
    response.headers_mut().insert(cookie.0, cookie.1);
    Ok(response)
}

/// The account a verified email signs in to: an existing one, or a new
/// member when `OIDC_CREATE_USERS` allows.
async fn account(
    ready: &Ready,
    sso: &Sso,
    claims: &Value,
    email: &str,
    now: i64,
) -> Result<hywarp_db::User, &'static str> {
    let found = ready
        .db
        .credentials_by_email(email)
        .await
        .map_err(|_| "failed")?;
    match found {
        Some(credentials) if credentials.user.disabled => Err("disabled"),
        Some(credentials) => {
            // The provider vouches for the email.
            ready
                .db
                .set_email_verified(credentials.user.id, now)
                .await
                .map_err(|_| "failed")?;
            Ok(credentials.user)
        }
        None if sso.create_users => {
            let name = claims
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| !n.trim().is_empty())
                .unwrap_or(email);
            ready
                .db
                .create_user(&hywarp_db::NewUser {
                    email,
                    name: name.trim(),
                    role: hywarp_db::Role::Member,
                    // No password matches: this account signs in with the
                    // provider, or after a password reset.
                    password_hash: "sso",
                    change: hywarp_db::Change { at: now, by: None },
                    email_verified: true,
                })
                .await
                .map_err(|_| "failed")
        }
        None => Err("no_account"),
    }
}
