// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tags of a workspace (docs/API.md, docs/adr/0017-tags.md).
//!
//! Like links, every handler finds the caller's role in the workspace
//! first, and a workspace they are not a member of answers `404`. Members
//! and up create tags (also by naming new ones on a link); admins and
//! owners rename, delete and restore them; viewers read.

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use hywarp_db::{DbError, Tag, TagVersion, WorkspaceRole};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::links::role_in;
use crate::{ApiError, Authed, Body};

fn tag_json(tag: &Tag) -> Value {
    json!({
        "id": tag.id,
        "workspace_id": tag.workspace_id,
        "name": tag.name,
        "links": tag.links,
        "created_at": tag.created_at,
        "updated_at": tag.updated_at,
        "created_by": tag.created_by,
        "updated_by": tag.updated_by,
        "deleted_at": tag.deleted_at,
        "deleted_by": tag.deleted_by,
    })
}

fn version_json(version: &TagVersion) -> Value {
    json!({
        "version": version.version,
        "change": version.change_type,
        "changed_at": version.changed_at,
        "changed_by": version.changed_by,
        "name": version.name,
    })
}

fn list_json(tags: &[Tag]) -> Response {
    let items: Vec<Value> = tags.iter().map(tag_json).collect();
    Json(json!({ "items": items })).into_response()
}

/// Records what happened to a tag, in its workspace's log with its name
/// when the tag can be read.
pub(crate) async fn record(authed: &Authed, action: &str, id: i64) {
    let target = format!("tag:{id}");
    let tag = authed.ready.db.tag(id).await.ok().flatten();
    let scope = tag.as_ref().map(|tag| crate::audit::Scope {
        workspace_id: tag.workspace_id,
        detail: Some(&tag.name),
    });
    crate::audit::write(
        &authed.ready,
        authed.now,
        Some(&authed.user),
        action,
        Some(&target),
        &authed.ip.0,
        scope,
    )
    .await;
}

/// A tag and the caller's role in its workspace; `404` when there is no
/// such tag, or it is in a workspace they are not a member of, or its
/// state is not `deleted`.
async fn find(authed: &Authed, id: i64, deleted: bool) -> Result<(Tag, WorkspaceRole), ApiError> {
    let tag = authed
        .ready
        .db
        .tag(id)
        .await?
        .filter(|tag| tag.deleted_at.is_some() == deleted)
        .ok_or_else(ApiError::not_found)?;
    let role = role_in(authed, tag.workspace_id).await?;
    Ok((tag, role))
}

/// `403` unless `role` renames, deletes and restores tags.
fn may_manage(role: WorkspaceRole) -> Result<(), ApiError> {
    if role.can_change_any() {
        Ok(())
    } else {
        Err(ApiError::forbidden(
            "Only admins and owners can manage tags.",
        ))
    }
}

/// A tag name as sent, checked.
fn check(name: &str) -> Result<String, ApiError> {
    hywarp_links::check_tag(name).map_err(|err| ApiError::field("name", err))
}

/// `GET /api/v1/workspaces/{id}/tags`: live tags by name with how many
/// live links have each, for every member.
pub(crate) async fn list(
    authed: Authed,
    Path(workspace_id): Path<i64>,
) -> Result<Response, ApiError> {
    role_in(&authed, workspace_id).await?;
    let tags = authed.ready.db.list_tags(workspace_id).await?;
    Ok(list_json(&tags))
}

/// `GET /api/v1/workspaces/{id}/tags/deleted`: deleted tags, for admins
/// and owners.
pub(crate) async fn deleted(
    authed: Authed,
    Path(workspace_id): Path<i64>,
) -> Result<Response, ApiError> {
    let role = role_in(&authed, workspace_id).await?;
    if !role.can_change_any() {
        return Err(ApiError::forbidden(
            "Only admins and owners see deleted tags.",
        ));
    }
    let tags = authed.ready.db.list_deleted_tags(workspace_id).await?;
    Ok(list_json(&tags))
}

#[derive(Deserialize)]
pub(crate) struct Named {
    name: String,
}

/// `POST /api/v1/workspaces/{id}/tags`: a new tag. Not for viewers.
pub(crate) async fn create(
    authed: Authed,
    Path(workspace_id): Path<i64>,
    Body(body): Body<Named>,
) -> Result<Response, ApiError> {
    let role = role_in(&authed, workspace_id).await?;
    if !role.can_create() {
        return Err(ApiError::forbidden("Viewers cannot create tags."));
    }
    let name = check(&body.name)?;
    match authed
        .ready
        .db
        .create_tag(workspace_id, &name, &authed.change())
        .await
    {
        Ok(tag) => {
            record(&authed, "tag.created", tag.id).await;
            tracing::info!(
                by = authed.user.id,
                tag_id = tag.id,
                workspace_id,
                "tag created"
            );
            Ok((StatusCode::CREATED, Json(tag_json(&tag))).into_response())
        }
        Err(DbError::Conflict) => Err(ApiError::field(
            "name",
            "This tag name is taken. Choose another.",
        )),
        Err(err) => Err(err.into()),
    }
}

/// `PATCH /api/v1/tags/{id}`: renames a tag, for admins and owners. Every
/// link that has it shows the new name.
pub(crate) async fn rename(
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<Named>,
) -> Result<Response, ApiError> {
    let (_, role) = find(&authed, id, false).await?;
    may_manage(role)?;
    let name = check(&body.name)?;
    match authed
        .ready
        .db
        .rename_tag(id, &name, &authed.change())
        .await
    {
        Ok(Some(tag)) => {
            record(&authed, "tag.updated", id).await;
            tracing::info!(by = authed.user.id, tag_id = id, "tag renamed");
            Ok(Json(tag_json(&tag)).into_response())
        }
        // Deleted in the meantime.
        Ok(None) => Err(ApiError::not_found()),
        Err(DbError::Conflict) => Err(ApiError::field(
            "name",
            "This tag name is taken. Choose another.",
        )),
        Err(err) => Err(err.into()),
    }
}

/// `DELETE /api/v1/tags/{id}`: a soft delete, for admins and owners. The
/// links lose the tag, and have it again if it is restored.
pub(crate) async fn delete(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (_, role) = find(&authed, id, false).await?;
    may_manage(role)?;
    if !authed.ready.db.delete_tag(id, &authed.change()).await? {
        return Err(ApiError::not_found());
    }
    record(&authed, "tag.deleted", id).await;
    tracing::info!(by = authed.user.id, tag_id = id, "tag deleted");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/v1/tags/{id}/restore`: for admins and owners.
pub(crate) async fn restore(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (_, role) = find(&authed, id, true).await?;
    may_manage(role)?;
    match authed.ready.db.restore_tag(id, &authed.change()).await {
        Ok(Some(tag)) => {
            record(&authed, "tag.restored", id).await;
            tracing::info!(by = authed.user.id, tag_id = id, "tag restored");
            Ok(Json(tag_json(&tag)).into_response())
        }
        // Restored in the meantime.
        Ok(None) => Err(ApiError::not_found()),
        Err(DbError::Conflict) => Err(ApiError::conflict(
            "Another tag has taken its name since. Rename that one first.",
        )),
        Err(err) => Err(err.into()),
    }
}

/// `GET /api/v1/tags/{id}/history`: every version of a tag, live or
/// deleted, for every member.
pub(crate) async fn history(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let tag = authed
        .ready
        .db
        .tag(id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    role_in(&authed, tag.workspace_id).await?;
    let versions = authed.ready.db.tag_history(id).await?;
    let items: Vec<Value> = versions.iter().map(version_json).collect();
    Ok(Json(json!({ "items": items })).into_response())
}
