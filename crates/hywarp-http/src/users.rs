// SPDX-License-Identifier: AGPL-3.0-or-later

//! User management, for admins (docs/API.md).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use hywarp_db::{DbError, NewUser, Role, UserPatch};
use hywarp_setup::FieldErrors;
use serde::Deserialize;
use serde_json::json;

use crate::auth::user_json;
use crate::{Admin, ApiError, App, Body};

/// Largest page.
const MAX_PER_PAGE: i64 = 100;

#[derive(Deserialize)]
pub(crate) struct Page {
    pub(crate) page: Option<i64>,
    pub(crate) per_page: Option<i64>,
}

impl Page {
    /// The page size and number asked for, within bounds.
    pub(crate) fn resolve(&self) -> (i64, i64) {
        let per_page = self.per_page.unwrap_or(20).clamp(1, MAX_PER_PAGE);
        let number = self.page.unwrap_or(1).clamp(1, i64::MAX / MAX_PER_PAGE);
        (per_page, number)
    }
}

/// `GET /api/v1/users`.
pub(crate) async fn list(
    Admin(authed): Admin,
    Query(page): Query<Page>,
) -> Result<Response, ApiError> {
    let (per_page, number) = page.resolve();
    let (users, total) = authed
        .ready
        .db
        .list_users(per_page, (number - 1) * per_page)
        .await?;
    Ok(Json(json!({
        "items": users.iter().map(user_json).collect::<Vec<_>>(),
        "total": total,
        "page": number,
        "per_page": per_page,
    }))
    .into_response())
}

fn role(name: &str) -> Result<Role, String> {
    Role::parse(name).ok_or_else(|| "Choose admin or member.".into())
}

#[derive(Deserialize)]
pub(crate) struct Create {
    email: String,
    name: String,
    role: String,
    password: String,
}

/// `POST /api/v1/users`.
pub(crate) async fn create(
    State(app): State<App>,
    Admin(authed): Admin,
    Body(body): Body<Create>,
) -> Result<Response, ApiError> {
    let mut errors = FieldErrors::new();
    let email = hywarp_setup::check_email(&body.email)
        .map_err(|e| errors.insert("email", e))
        .ok();
    let name = hywarp_setup::check_name(&body.name)
        .map_err(|e| errors.insert("name", e))
        .ok();
    let role = role(&body.role).map_err(|e| errors.insert("role", e)).ok();
    let policy = hywarp_auth::check_password_policy(&body.password)
        .map_err(|e| errors.insert("password", e))
        .ok();
    let (Some(email), Some(name), Some(role), Some(())) = (email, name, role, policy) else {
        return Err(ApiError::invalid(errors));
    };
    let password_hash = app.hash(body.password).await?;
    let created = authed
        .ready
        .db
        .create_user(&NewUser {
            email: &email,
            name: &name,
            role,
            password_hash: &password_hash,
            change: authed.change(),
            email_verified: true,
        })
        .await;
    match created {
        Ok(user) => {
            let target = format!("user:{}", user.id);
            let actor = Some(&authed.user);
            let ip = &authed.ip.0;
            crate::audit::record(
                &authed.ready,
                authed.now,
                actor,
                "user.created",
                Some(&target),
                ip,
            )
            .await;
            tracing::info!(by = authed.user.id, user_id = user.id, "user created");
            Ok((StatusCode::CREATED, Json(user_json(&user))).into_response())
        }
        Err(DbError::Conflict) => Err(ApiError::conflict("A user with that email exists already.")),
        Err(err) => Err(err.into()),
    }
}

#[derive(Deserialize)]
pub(crate) struct Update {
    name: Option<String>,
    role: Option<String>,
    disabled: Option<bool>,
}

/// `PATCH /api/v1/users/{id}`. An admin cannot demote or disable
/// themselves; since they are an active admin, another admin always
/// remains.
pub(crate) async fn update(
    Admin(authed): Admin,
    Path(id): Path<i64>,
    Body(body): Body<Update>,
) -> Result<Response, ApiError> {
    let mut errors = FieldErrors::new();
    let name = body
        .name
        .as_deref()
        .map(hywarp_setup::check_name)
        .transpose()
        .map_err(|e| errors.insert("name", e))
        .ok()
        .flatten();
    let role = body
        .role
        .as_deref()
        .map(role)
        .transpose()
        .map_err(|e| errors.insert("role", e))
        .ok()
        .flatten();
    if !errors.is_empty() {
        return Err(ApiError::invalid(errors));
    }
    let demotes = role == Some(Role::Member) || body.disabled == Some(true);
    if id == authed.user.id && demotes {
        return Err(ApiError::conflict("You cannot demote or disable yourself."));
    }
    let db = &authed.ready.db;
    let patch = UserPatch {
        name: name.as_deref(),
        role,
        disabled: body.disabled,
    };
    let user = db
        .update_user(id, &patch, &authed.change())
        .await?
        .ok_or_else(ApiError::not_found)?;
    if user.disabled {
        db.delete_user_sessions(id, None).await?;
    }
    let target = format!("user:{id}");
    crate::audit::record(
        &authed.ready,
        authed.now,
        Some(&authed.user),
        "user.updated",
        Some(&target),
        &authed.ip.0,
    )
    .await;
    tracing::info!(by = authed.user.id, user_id = id, "user updated");
    Ok(Json(user_json(&user)).into_response())
}

/// `DELETE /api/v1/users/{id}`. The organizations the user was the only
/// Owner of are handed on in the same write (ADR 0012), each change
/// audited.
pub(crate) async fn delete(
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    if id == authed.user.id {
        return Err(ApiError::conflict("You cannot delete yourself."));
    }
    let succession = authed
        .ready
        .db
        .delete_user(id, &authed.change())
        .await?
        .ok_or_else(ApiError::not_found)?;
    let mut events = vec![("user.deleted", format!("user:{id}"), None)];
    for (workspace_id, user_id) in &succession.promoted {
        let target = format!("organization:{workspace_id}:user:{user_id}");
        events.push(("member.promoted", target, Some(*workspace_id)));
    }
    for workspace_id in &succession.deleted {
        events.push((
            "organization.deleted",
            format!("organization:{workspace_id}"),
            Some(*workspace_id),
        ));
    }
    for workspace_id in &succession.ownerless {
        events.push((
            "organization.ownerless",
            format!("organization:{workspace_id}"),
            Some(*workspace_id),
        ));
    }
    for (action, target, workspace_id) in &events {
        let scope = workspace_id.map(|workspace_id| crate::audit::Scope {
            workspace_id,
            detail: None,
        });
        crate::audit::write(
            &authed.ready,
            authed.now,
            Some(&authed.user),
            action,
            Some(target),
            &authed.ip.0,
            scope,
        )
        .await;
    }
    let ownerless = succession.ownerless.len();
    tracing::info!(by = authed.user.id, user_id = id, ownerless, "user deleted");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `GET /api/v1/users/deleted`: deleted users, which can be restored.
pub(crate) async fn deleted(
    Admin(authed): Admin,
    Query(page): Query<Page>,
) -> Result<Response, ApiError> {
    let (per_page, number) = page.resolve();
    let (users, total) = authed
        .ready
        .db
        .list_deleted_users(per_page, (number - 1) * per_page)
        .await?;
    let items: Vec<_> = users
        .iter()
        .map(|deleted| {
            json!({
                "user": user_json(&deleted.user),
                "deleted_at": deleted.deleted_at,
                "deleted_by": deleted.deleted_by,
            })
        })
        .collect();
    Ok(Json(json!({
        "items": items,
        "total": total,
        "page": number,
        "per_page": per_page,
    }))
    .into_response())
}

/// `POST /api/v1/users/{id}/restore`.
pub(crate) async fn restore(
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let restored = authed.ready.db.restore_user(id, &authed.change()).await;
    match restored {
        Ok(Some(user)) => {
            let target = format!("user:{id}");
            let actor = Some(&authed.user);
            let ip = &authed.ip.0;
            crate::audit::record(
                &authed.ready,
                authed.now,
                actor,
                "user.restored",
                Some(&target),
                ip,
            )
            .await;
            tracing::info!(by = authed.user.id, user_id = id, "user restored");
            Ok(Json(user_json(&user)).into_response())
        }
        Ok(None) => Err(ApiError::not_found()),
        Err(DbError::Conflict) => Err(ApiError::conflict(
            "Another user has this email now. Change or delete that user first.",
        )),
        Err(err) => Err(err.into()),
    }
}

/// `GET /api/v1/users/{id}/history`: every version, oldest first.
pub(crate) async fn history(
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let versions = authed.ready.db.user_history(id).await?;
    if versions.is_empty() {
        return Err(ApiError::not_found());
    }
    let items: Vec<_> = versions
        .iter()
        .map(|v| {
            json!({
                "version": v.version,
                "change": v.change_type,
                "changed_at": v.changed_at,
                "changed_by": v.changed_by,
                "email": v.email,
                "name": v.name,
                "role": v.role,
                "totp_enabled": v.totp_enabled != 0,
                "disabled": v.disabled != 0,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}
