// SPDX-License-Identifier: AGPL-3.0-or-later

//! The browser wizard's API (docs/API.md, docs/SETUP_WIZARD.md). Answers
//! are held here, keyed by the setup cookie, never in the browser.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hywarp_setup::Answers;
use serde::Deserialize;
use serde_json::json;

use crate::{ApiError, App, Body, ClientIp, Mode, Ready, cookies};

/// Wrong secrets allowed per client address per window.
const SECRET_TRIES: usize = 5;
/// Wizard sessions kept at once; the oldest goes first.
const MAX_SESSIONS: usize = 8;

struct WizardSession {
    csrf_token: String,
    answers: Answers,
}

/// The setup mode state.
pub(crate) struct Wizard {
    home: PathBuf,
    env: HashMap<String, String>,
    secret: String,
    /// By token hash, oldest first.
    sessions: Vec<(String, WizardSession)>,
}

impl Wizard {
    pub(crate) fn new(home: PathBuf, env: HashMap<String, String>, secret: String) -> Wizard {
        Wizard {
            home,
            env,
            secret,
            sessions: Vec::new(),
        }
    }
}

/// `GET /api/v1/setup/status`.
pub(crate) async fn status(State(app): State<App>) -> Response {
    let setup_required = matches!(&*app.inner.mode.read().await, Mode::Setup(_));
    Json(json!({"setup_required": setup_required})).into_response()
}

#[derive(Deserialize)]
pub(crate) struct Unlock {
    secret: String,
}

/// `POST /api/v1/setup/unlock`.
pub(crate) async fn unlock(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Body(body): Body<Unlock>,
) -> Result<Response, ApiError> {
    let key = format!("setup:{ip}");
    let now = app.now();
    app.inner
        .setup_limiter
        .lock()
        .await
        .check(&key, SECRET_TRIES, now)
        .map_err(ApiError::too_many)?;
    let mut mode = app.inner.mode.write().await;
    let Mode::Setup(wizard) = &mut *mode else {
        return Err(ApiError::not_found());
    };
    if !hywarp_auth::secrets_match(body.secret.trim(), &wizard.secret) {
        app.inner.setup_limiter.lock().await.fail(&key, now);
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "That access secret is not right.",
        ));
    }
    app.inner.setup_limiter.lock().await.clear(&key);
    let (token, csrf_token) = app.tokens()?;
    if wizard.sessions.len() >= MAX_SESSIONS {
        wizard.sessions.remove(0);
    }
    wizard.sessions.push((
        hywarp_auth::token_hash(&token),
        WizardSession {
            csrf_token: csrf_token.clone(),
            answers: Answers::default(),
        },
    ));
    let cookie = cookies::set(
        cookies::SETUP,
        &token,
        "/api/v1/setup",
        "Strict",
        3600,
        false,
    );
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(json!({"csrf_token": csrf_token})),
    )
        .into_response())
}

/// The caller's answers: `401` without an unlocked session, `403` without
/// its CSRF token.
fn session_answers<'a>(
    wizard: &'a mut Wizard,
    headers: &HeaderMap,
) -> Result<&'a mut Answers, ApiError> {
    let locked = || ApiError::new(StatusCode::UNAUTHORIZED, "Enter the access secret first.");
    let hash = cookies::get(headers, cookies::SETUP)
        .map(hywarp_auth::token_hash)
        .ok_or_else(locked)?;
    let session = wizard
        .sessions
        .iter_mut()
        .find(|(token_hash, _)| *token_hash == hash)
        .map(|(_, session)| session)
        .ok_or_else(locked)?;
    let sent = headers
        .get("x-csrf-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if hywarp_auth::secrets_match(sent, &session.csrf_token) {
        Ok(&mut session.answers)
    } else {
        Err(ApiError::forbidden(
            "The request is missing its security token. Reload the page.",
        ))
    }
}

/// Runs `step` on the caller's answers; `404` once installed.
async fn with_answers<T>(
    app: &App,
    headers: &HeaderMap,
    step: impl FnOnce(&mut Answers, &PathBuf) -> T,
) -> Result<T, ApiError> {
    let mut mode = app.inner.mode.write().await;
    let Mode::Setup(wizard) = &mut *mode else {
        return Err(ApiError::not_found());
    };
    let home = wizard.home.clone();
    session_answers(wizard, headers).map(|answers| step(answers, &home))
}

fn no_content() -> Response {
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
pub(crate) struct ServerStep {
    public_url: String,
    bind_host: String,
    port: i64,
    behind_proxy: bool,
}

/// `POST /api/v1/setup/server`.
pub(crate) async fn server(
    State(app): State<App>,
    headers: HeaderMap,
    Body(body): Body<ServerStep>,
) -> Result<Response, ApiError> {
    let checked = hywarp_setup::check_server(
        &body.public_url,
        &body.bind_host,
        body.port,
        body.behind_proxy,
    )
    .map_err(ApiError::invalid);
    with_answers(&app, &headers, |answers, _| {
        checked.map(|server| {
            answers.server = Some(server);
            no_content()
        })
    })
    .await
    .and_then(|result| result)
}

#[derive(Deserialize)]
pub(crate) struct DatabaseStep {
    kind: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    path: String,
}

/// `POST /api/v1/setup/database`: checks the session first, then connects
/// without holding the state lock.
pub(crate) async fn database(
    State(app): State<App>,
    headers: HeaderMap,
    Body(body): Body<DatabaseStep>,
) -> Result<Response, ApiError> {
    let home = with_answers(&app, &headers, |_, home| home.clone()).await?;
    let target = if body.kind == "sqlite" {
        &body.path
    } else {
        &body.url
    };
    let checked = hywarp_setup::check_database(&body.kind, target, &home)
        .await
        .map_err(ApiError::invalid);
    with_answers(&app, &headers, |answers, _| {
        checked.map(|database| {
            answers.database = Some(database);
            no_content()
        })
    })
    .await
    .and_then(|result| result)
}

#[derive(Deserialize)]
pub(crate) struct AdminStep {
    name: String,
    email: String,
    password: String,
}

/// `POST /api/v1/setup/admin`.
pub(crate) async fn admin(
    State(app): State<App>,
    headers: HeaderMap,
    Body(body): Body<AdminStep>,
) -> Result<Response, ApiError> {
    let checked = hywarp_setup::check_admin(&body.name, &body.email, &body.password)
        .map_err(ApiError::invalid);
    with_answers(&app, &headers, |answers, _| {
        checked.map(|admin| {
            answers.admin = Some(admin);
            no_content()
        })
    })
    .await
    .and_then(|result| result)
}

fn incomplete() -> ApiError {
    ApiError::conflict("Answer every step first.")
}

/// `GET /api/v1/setup/review`.
pub(crate) async fn review(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let review = with_answers(&app, &headers, |answers, _| answers.review()).await?;
    let review = review.ok_or_else(incomplete)?;
    Ok(Json(json!({
        "public_url": review.public_url,
        "bind_host": review.bind_host,
        "port": review.port,
        "behind_proxy": review.behind_proxy,
        "database": review.database,
        "admin_email": review.admin_email,
    }))
    .into_response())
}

/// `POST /api/v1/setup/install`: runs the install, then switches the
/// running server to ready mode and tells the binary.
pub(crate) async fn install(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    // The write lock is held through the install, so a second install
    // waits and then finds the application ready.
    let mut mode = app.inner.mode.write().await;
    let Mode::Setup(wizard) = &mut *mode else {
        return Err(ApiError::not_found());
    };
    let answers = session_answers(wizard, &headers)?.clone();
    answers.review().ok_or_else(incomplete)?;
    let (home, env) = (wizard.home.clone(), wizard.env.clone());
    let installed = hywarp_setup::install(&home, &env, &answers, app.now())
        .await
        .map_err(|err| match err {
            hywarp_setup::InstallError::EmailTaken => ApiError::field("email", err.to_string()),
            other => {
                tracing::error!(error = %other, "install failed");
                ApiError::conflict(&other.to_string())
            }
        })?;
    let public_url = installed.config.server.public_url.as_str().to_string();
    // A GeoIP database named in the environment is opened when the server
    // next starts, where a file that cannot be read stops it with a message
    // (ADR 0022); the wizard itself writes no such setting.
    let ready = Ready {
        db: installed.db,
        config: Arc::new(installed.config),
        geo: Arc::new(crate::GeoIp::none()),
    };
    // A server that joined an installation another one made created no
    // admin (docs/adr/0024-several-instances.md).
    let (event, admin) = if installed.joined {
        ("setup.joined", None)
    } else {
        (
            "setup.completed",
            answers.admin.as_ref().map(|admin| admin.email.as_str()),
        )
    };
    crate::audit::record(&ready, app.now(), None, event, admin, &ip).await;
    *mode = Mode::Ready(ready.clone());
    app.inner.installed.send_replace(Some(ready));
    let joined = installed.joined;
    tracing::info!(public_url, joined, "setup complete");
    Ok(Json(json!({"public_url": public_url, "joined": joined})).into_response())
}
