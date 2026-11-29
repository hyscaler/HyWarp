// SPDX-License-Identifier: AGPL-3.0-or-later

//! Personal API tokens (docs/API.md): `Authorization: Bearer <token>` acts
//! as the token's owner. Only the SHA-256 is stored; the token is shown
//! once.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use hywarp_db::{ApiToken, NewApiToken};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Admin, ApiError, App, Authed, Body, ClientIp};

/// What every token starts with, so leaked ones are easy to find.
pub const TOKEN_PREFIX: &str = "hywarp_";
/// The token's first characters kept to tell tokens apart.
const SHOWN: usize = 12;
/// A token's longest life.
const MAX_DAYS: i64 = 3650;
/// Last use is written at most this often, in seconds.
const TOUCH_EVERY: i64 = 60;

/// The bearer token of a request, if it sends one.
pub(crate) fn bearer(parts: &Parts) -> Option<&str> {
    parts
        .headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
}

/// The owner of a token in use; `401` otherwise. No CSRF check: a browser
/// never sends the header by itself.
pub(crate) async fn authenticate(
    app: &App,
    parts: &Parts,
    token: &str,
) -> Result<Authed, ApiError> {
    let ready = app.ready_state().await?;
    let now = app.now();
    let (id, user_id, last_used) = ready
        .db
        .api_token(&hywarp_auth::token_hash(token.trim()), now)
        .await?
        .ok_or_else(ApiError::unauthorized)?;
    let user = ready
        .db
        .user(user_id)
        .await?
        .filter(|user| !user.disabled)
        .ok_or_else(ApiError::unauthorized)?;
    if last_used.is_none_or(|at| now - at >= TOUCH_EVERY) {
        ready.db.touch_api_token(id, now).await?;
    }
    let ip = ClientIp::from_parts(parts, ready.config.server.behind_proxy);
    Ok(Authed {
        user,
        session: None,
        ready,
        ip,
        now,
    })
}

fn token_fields(token: &ApiToken) -> Map<String, Value> {
    Map::from_iter([
        ("id".into(), json!(token.id)),
        ("user_id".into(), json!(token.user_id)),
        ("user_email".into(), json!(token.user_email)),
        ("name".into(), json!(token.name)),
        ("prefix".into(), json!(token.prefix)),
        ("created_at".into(), json!(token.created_at)),
        ("last_used_at".into(), json!(token.last_used_at)),
        ("expires_at".into(), json!(token.expires_at)),
    ])
}

fn list_json(tokens: &[ApiToken]) -> Response {
    let items: Vec<Value> = tokens
        .iter()
        .map(|token| Value::Object(token_fields(token)))
        .collect();
    Json(json!({ "items": items })).into_response()
}

/// `GET /api/v1/me/tokens`.
pub(crate) async fn mine(authed: Authed) -> Result<Response, ApiError> {
    let tokens = authed
        .ready
        .db
        .list_api_tokens(Some(authed.user.id))
        .await?;
    Ok(list_json(&tokens))
}

#[derive(Deserialize)]
pub(crate) struct Create {
    name: String,
    expires_in_days: Option<i64>,
}

/// `POST /api/v1/me/tokens`: a new token, shown this once. Only from a
/// session: a token cannot make more tokens.
pub(crate) async fn create(
    State(app): State<App>,
    authed: Authed,
    Body(body): Body<Create>,
) -> Result<Response, ApiError> {
    if authed.session.is_none() {
        return Err(ApiError::forbidden(
            "Make tokens in the application, not with another token.",
        ));
    }
    let name = hywarp_setup::check_name(&body.name).map_err(|err| ApiError::field("name", err))?;
    let expires_at = match body.expires_in_days {
        Some(days) if (1..=MAX_DAYS).contains(&days) => Some(authed.now + days * 86_400),
        Some(_) => {
            return Err(ApiError::field(
                "expires_in_days",
                format!("Use a number of days between 1 and {MAX_DAYS}."),
            ));
        }
        None => None,
    };
    let secret = app.random::<32>()?;
    let token = format!("{TOKEN_PREFIX}{}", hywarp_auth::encode_token(&secret));
    let prefix: String = token.chars().take(SHOWN).collect();
    let created = authed
        .ready
        .db
        .create_api_token(&NewApiToken {
            user_id: authed.user.id,
            name: &name,
            token_hash: &hywarp_auth::token_hash(&token),
            prefix: &prefix,
            expires_at,
            now: authed.now,
        })
        .await?;
    let target = format!("token:{}", created.id);
    let actor = Some(&authed.user);
    crate::audit::record(
        &authed.ready,
        authed.now,
        actor,
        "token.created",
        Some(&target),
        &authed.ip.0,
    )
    .await;
    tracing::info!(
        user_id = authed.user.id,
        token_id = created.id,
        "API token created"
    );
    let mut answer = token_fields(&created);
    answer.insert("token".into(), Value::String(token));
    Ok((StatusCode::CREATED, Json(Value::Object(answer))).into_response())
}

/// `DELETE /api/v1/me/tokens/{id}`.
pub(crate) async fn revoke_mine(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    revoke(&authed, id, Some(authed.user.id)).await
}

/// `GET /api/v1/tokens`: every token in use, for admins.
pub(crate) async fn all(Admin(authed): Admin) -> Result<Response, ApiError> {
    let tokens = authed.ready.db.list_api_tokens(None).await?;
    Ok(list_json(&tokens))
}

/// `DELETE /api/v1/tokens/{id}`: an admin revokes anyone's token.
pub(crate) async fn revoke_any(
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    revoke(&authed, id, None).await
}

async fn revoke(authed: &Authed, id: i64, owner: Option<i64>) -> Result<Response, ApiError> {
    if !authed
        .ready
        .db
        .revoke_api_token(id, owner, &authed.change())
        .await?
    {
        return Err(ApiError::not_found());
    }
    let target = format!("token:{id}");
    let actor = Some(&authed.user);
    crate::audit::record(
        &authed.ready,
        authed.now,
        actor,
        "token.revoked",
        Some(&target),
        &authed.ip.0,
    )
    .await;
    tracing::info!(by = authed.user.id, token_id = id, "API token revoked");
    Ok(StatusCode::NO_CONTENT.into_response())
}
