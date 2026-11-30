// SPDX-License-Identifier: AGPL-3.0-or-later

//! An optional CAPTCHA on the public forms (ADR 0020, docs/API.md): off
//! unless `CAPTCHA_PROVIDER`, `CAPTCHA_SITE_KEY` and `CAPTCHA_SECRET_KEY`
//! are set. The browser solves the provider's challenge and sends the
//! token it gets in `captcha_token`; the server asks the provider whether
//! the token is good before it hashes a password or sends an email.
//!
//! The server is the gate. A token that is missing, refused, used or
//! expired answers `422` on `captcha_token`. A provider that cannot be
//! asked answers `503`: the form stays closed rather than open to bots.

use std::time::Duration;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use http_body_util::Full;
use hywarp_config::Captcha;
use serde::Deserialize;
use serde_json::json;

use crate::outbound::{self, fail};
use crate::{ApiError, App, Ready};

/// The field of a request body that carries the token.
pub(crate) const FIELD: &str = "captcha_token";
/// How long the provider may take to answer.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The largest answer read from the provider; a real one is a few hundred
/// bytes.
const MAX_BODY: usize = 16_384;
/// The longest token sent on to the provider.
pub(crate) const MAX_TOKEN: usize = 8192;

pub(crate) const MISSING: &str = "Complete the challenge to continue.";
pub(crate) const FAILED: &str = "The challenge was not passed. Try it again.";
pub(crate) const USED: &str = "The challenge expired or was already used. Complete it again.";
pub(crate) const UNAVAILABLE: &str = "The challenge could not be checked. Try again in a moment.";

/// Error codes that say the token was used before or is too old.
const USED_CODES: [&str; 4] = [
    "timeout-or-duplicate",
    "expired-input-response",
    "already-seen-response",
    "invalid-or-already-seen-response",
];
/// Error codes that blame our request or the provider, not the visitor: a
/// wrong secret key, a malformed request, a fault on their side.
const OUR_CODES: [&str; 6] = [
    "missing-input-secret",
    "invalid-input-secret",
    "invalid-parsed-secret",
    "sitekey-secret-mismatch",
    "bad-request",
    "internal-error",
];

/// A provider's answer to a token check. The three providers agree on
/// these two fields; whatever else they send is not used.
#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct Verdict {
    /// Whether the token is good.
    pub success: bool,
    /// Why not, in the provider's codes.
    #[serde(rename = "error-codes", default)]
    pub error_codes: Vec<String>,
}

/// Reads a provider's answer: one JSON object with a boolean `success`
/// and, when present, a list of strings in `error-codes`. Anything else
/// is no verdict at all.
pub fn parse_verdict(bytes: &[u8]) -> Option<Verdict> {
    // serde reads a struct from a JSON array of its fields too.
    let object = bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'{');
    serde_json::from_slice(bytes).ok().filter(|_| object)
}

/// What to tell the visitor about a refused token, or `None` when the
/// refusal is not theirs to fix.
pub fn refusal(codes: &[String]) -> Option<&'static str> {
    let any = |list: &[&str]| codes.iter().any(|code| list.contains(&code.as_str()));
    if any(&OUR_CODES) {
        None
    } else if any(&USED_CODES) {
        Some(USED)
    } else {
        Some(FAILED)
    }
}

/// The codes that blame us, as a log line shows them: only codes from
/// our own list, so nothing a provider echoes back reaches the log.
pub(crate) fn shown(codes: &[String]) -> String {
    let ours: Vec<&str> = OUR_CODES
        .into_iter()
        .filter(|ours| codes.iter().any(|code| code == ours))
        .collect();
    ours.join(",")
}

/// Why a token did not pass.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// The visitor can try again: what to tell them.
    Token(&'static str),
    /// The provider gave no verdict: the reason, for the log. It never
    /// holds the token or the secret key.
    Provider(String),
}

/// Asks the provider whether `token` is good.
pub(crate) async fn ask(
    app: &App,
    captcha: &Captcha,
    token: &str,
    ip: &str,
) -> Result<(), Refused> {
    let url = app
        .inner
        .runtime
        .captcha_verify_url
        .as_deref()
        .unwrap_or(captcha.provider.verify_url());
    let mut form = vec![("secret", captcha.secret_key.expose()), ("response", token)];
    if captcha.send_client_ip {
        form.push(("remoteip", ip));
    }
    let request = Request::builder()
        .method(Method::POST)
        .uri(url)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::ACCEPT, "application/json")
        .body(Full::new(Bytes::from(
            serde_urlencoded::to_string(&form).unwrap_or_default(),
        )))
        .map_err(fail);
    let answer = match request {
        Ok(request) => outbound::fetch(request, TIMEOUT, MAX_BODY).await,
        Err(err) => Err(err),
    };
    let verdict = answer.and_then(|bytes| {
        parse_verdict(&bytes).ok_or_else(|| "the answer is not a verdict".to_string())
    });
    match verdict {
        Ok(verdict) if verdict.success => Ok(()),
        Ok(verdict) => Err(refusal(&verdict.error_codes).map_or_else(
            || {
                Refused::Provider(format!(
                    "it refused our request: {}",
                    shown(&verdict.error_codes)
                ))
            },
            Refused::Token,
        )),
        Err(reason) => Err(Refused::Provider(reason)),
    }
}

/// Checks the `token` a form carried: `422` on `captcha_token` when the
/// visitor can try again, `503` and a log line when the provider gave no
/// verdict.
pub(crate) async fn check(
    app: &App,
    captcha: &Captcha,
    token: Option<&str>,
    ip: &str,
) -> Result<(), ApiError> {
    let token = token
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| ApiError::field(FIELD, MISSING))?;
    if token.len() > MAX_TOKEN {
        return Err(ApiError::field(FIELD, FAILED));
    }
    ask(app, captcha, token, ip)
        .await
        .map_err(|refused| match refused {
            Refused::Token(message) => ApiError::field(FIELD, message),
            Refused::Provider(reason) => {
                let provider = captcha.provider.as_str();
                tracing::warn!(provider, reason, "the CAPTCHA provider gave no verdict");
                ApiError::new(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE)
            }
        })
}

/// The gate of a form that always carries the challenge: passes when no
/// CAPTCHA is configured, otherwise only with a good token.
pub(crate) async fn guard(
    app: &App,
    ready: &Ready,
    token: Option<&str>,
    ip: &str,
) -> Result<(), ApiError> {
    match &ready.config.captcha {
        Some(captcha) => check(app, captcha, token, ip).await,
        None => Ok(()),
    }
}

/// `GET /api/v1/auth/captcha`: whether the public forms carry a
/// challenge, and what the browser needs to show it. Never the secret
/// key.
pub(crate) async fn status(State(app): State<App>) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let answer = match &ready.config.captcha {
        Some(captcha) => json!({
            "enabled": true,
            "provider": captcha.provider.as_str(),
            "site_key": captcha.site_key,
        }),
        None => json!({"enabled": false}),
    };
    Ok(Json(answer).into_response())
}
