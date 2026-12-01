// SPDX-License-Identifier: AGPL-3.0-or-later

//! API tokens that belong to an organization
//! (docs/adr/0026-organization-tokens.md). `Authorization: Bearer <token>`
//! acts in that organization alone, with the role the token was made
//! with, on its links, tags and statistics: the routes that take an
//! [`Actor`]. Every other route takes [`crate::Authed`], which refuses
//! these tokens. Only the SHA-256 is stored; the token is shown once.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use hywarp_db::{NewOrganizationToken, OrganizationToken, WorkspaceRole};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::organizations::{managed, record};
use crate::{Actor, ApiError, App, Authed, Body, ClientIp, Who};

/// What every organization token starts with. A personal token starts
/// with `hywarp_` and an encoding without `-`, so the two never mix up.
pub const PREFIX: &str = "hywarp-org_";
/// The token's first characters kept to tell tokens apart.
const SHOWN: usize = 16;
/// A token's longest life, as for personal tokens.
const MAX_DAYS: i64 = 3650;
/// Last use is written at most this often, in seconds.
const TOUCH_EVERY: i64 = 60;

const ROLES: &str = "Choose admin, member or viewer.";

/// Whether a bearer token is an organization token.
pub(crate) fn is_one(token: &str) -> bool {
    token.trim().starts_with(PREFIX)
}

/// The answer of a route an organization token may not use: account,
/// site admin and token routes, and the organization's own settings.
pub(crate) fn not_here() -> ApiError {
    ApiError::forbidden(
        "Organization tokens work only on their organization's links, tags and statistics.",
    )
}

/// The token in use and its organization; `401` for a token that is
/// unknown, revoked, expired, or of a deleted organization. No CSRF
/// check: a browser never sends the header by itself.
pub(crate) async fn authenticate(app: &App, parts: &Parts, token: &str) -> Result<Actor, ApiError> {
    let ready = app.ready_state().await?;
    let now = app.now();
    let found = ready
        .db
        .organization_token(&hywarp_auth::token_hash(token.trim()), now)
        .await?
        .ok_or_else(ApiError::unauthorized)?;
    if found.last_used_at.is_none_or(|at| now - at >= TOUCH_EVERY) {
        ready.db.touch_organization_token(found.id, now).await?;
    }
    let ip = ClientIp::from_parts(parts, ready.config.server.behind_proxy);
    Ok(Actor {
        who: Who::Token(found),
        ready,
        ip,
        now,
    })
}

fn token_fields(token: &OrganizationToken) -> Map<String, Value> {
    Map::from_iter([
        ("id".into(), json!(token.id)),
        ("workspace_id".into(), json!(token.workspace_id)),
        ("name".into(), json!(token.name)),
        ("role".into(), json!(token.role.as_str())),
        ("prefix".into(), json!(token.prefix)),
        ("created_at".into(), json!(token.created_at)),
        ("created_by".into(), json!(token.created_by)),
        ("last_used_at".into(), json!(token.last_used_at)),
        ("expires_at".into(), json!(token.expires_at)),
    ])
}

/// `GET /api/v1/organizations/{id}/tokens`: the tokens not revoked, for
/// admins and owners.
pub(crate) async fn list(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    let tokens = authed.ready.db.organization_tokens(id).await?;
    let items: Vec<Value> = tokens
        .iter()
        .map(|token| Value::Object(token_fields(token)))
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Create {
    name: String,
    role: String,
    expires_in_days: Option<i64>,
}

/// `POST /api/v1/organizations/{id}/tokens`: a new token, shown this
/// once, for admins and owners, from a session: a token never makes
/// tokens. Its role is Admin, Member or Viewer, never Owner.
pub(crate) async fn create(
    State(app): State<App>,
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<Create>,
) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    if authed.session.is_none() {
        return Err(ApiError::forbidden(
            "Make tokens in the application, not with another token.",
        ));
    }
    let mut errors = hywarp_setup::FieldErrors::new();
    let name = hywarp_setup::check_name(&body.name)
        .map_err(|err| errors.insert("name", err))
        .ok();
    let role = WorkspaceRole::parse(&body.role).filter(|role| *role != WorkspaceRole::Owner);
    if role.is_none() {
        errors.insert("role", ROLES.into());
    }
    let expires_at = match body.expires_in_days {
        Some(days) if (1..=MAX_DAYS).contains(&days) => Some(authed.now + days * 86_400),
        Some(_) => {
            errors.insert(
                "expires_in_days",
                format!("Use a number of days between 1 and {MAX_DAYS}."),
            );
            None
        }
        None => None,
    };
    let (Some(name), Some(role)) = (name.filter(|_| errors.is_empty()), role) else {
        return Err(ApiError::invalid(errors));
    };
    let secret = app.random::<32>()?;
    let token = format!("{PREFIX}{}", hywarp_auth::encode_token(&secret));
    let prefix: String = token.chars().take(SHOWN).collect();
    let created = authed
        .ready
        .db
        .create_organization_token(&NewOrganizationToken {
            workspace_id: id,
            name: &name,
            role,
            token_hash: &hywarp_auth::token_hash(&token),
            prefix: &prefix,
            expires_at,
            change: authed.change(),
        })
        .await?;
    let target = format!("organization:{id}:token:{}", created.id);
    record(&authed, id, "org_token.created", &target, &created.name).await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        token_id = created.id,
        "organization token created"
    );
    let mut answer = token_fields(&created);
    answer.insert("token".into(), Value::String(token));
    Ok((StatusCode::CREATED, Json(Value::Object(answer))).into_response())
}

/// `DELETE /api/v1/organizations/{id}/tokens/{token_id}`: revokes a token
/// for good, for admins and owners.
pub(crate) async fn revoke(
    authed: Authed,
    Path((id, token_id)): Path<(i64, i64)>,
) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    let revoked = authed
        .ready
        .db
        .revoke_organization_token(id, token_id, &authed.change())
        .await?
        .ok_or_else(ApiError::not_found)?;
    let target = format!("organization:{id}:token:{token_id}");
    record(&authed, id, "org_token.revoked", &target, &revoked.name).await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        token_id,
        "organization token revoked"
    );
    Ok(StatusCode::NO_CONTENT.into_response())
}
