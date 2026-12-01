// SPDX-License-Identifier: AGPL-3.0-or-later

//! Abuse controls for site admins (docs/API.md,
//! docs/adr/0016-abuse-controls.md): blocked target hosts and link
//! takedowns. Every route takes the [`Admin`] extractor, so anyone else
//! gets `403`.
//!
//! A takedown is made by slug and shows only that link's slug, target and
//! workspace name: a site admin still sees no list of a workspace's links.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use hywarp_db::{BlockedHost, DbError, Takedown};
use hywarp_links::Blocklist;
use hywarp_setup::FieldErrors;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Admin, ApiError, App, Authed, Body, Ready};

/// Longest reason, in characters.
const REASON_MAX: usize = 500;

/// How long a server uses its copy of the blocked hosts before it asks the
/// database whether another server changed them, in seconds: the longest a
/// change made on one server takes to reach the others
/// (docs/adr/0024-several-instances.md).
pub(crate) const BLOCKLIST_CHECK_SECONDS: i64 = 5;

/// The blocked hosts in memory, with the version they were loaded at and
/// when that version was last confirmed.
#[derive(Clone, Debug)]
pub(crate) struct Cached {
    list: Arc<Blocklist>,
    version: i64,
    checked_at: i64,
}

impl Cached {
    /// The list, while its version was confirmed less than
    /// [`BLOCKLIST_CHECK_SECONDS`] before `now`.
    fn fresh(&self, now: i64) -> Option<Arc<Blocklist>> {
        (now - self.checked_at < BLOCKLIST_CHECK_SECONDS).then(|| self.list.clone())
    }
}

/// The blocked hosts in memory, so a redirect does not query them. A change
/// on this server drops the copy at once; a change on another one is seen
/// when the copy's version is next compared with the database's, at most
/// [`BLOCKLIST_CHECK_SECONDS`] later, and the list is loaded again only when
/// the version moved.
pub(crate) async fn blocklist(app: &App, ready: &Ready) -> Result<Arc<Blocklist>, ApiError> {
    let now = app.now();
    let cached = app.inner.blocklist.read().await.clone();
    if let Some(list) = cached.and_then(|cached| cached.fresh(now)) {
        return Ok(list);
    }
    // Loaded under the write lock: a change that drops the cache waits for
    // a load in flight, so an old list never outlives it.
    let mut slot = app.inner.blocklist.write().await;
    // Another request may have checked or loaded it while this one waited.
    if let Some(list) = slot.as_ref().and_then(|cached| cached.fresh(now)) {
        return Ok(list);
    }
    // The version first: a change that lands between the two reads makes
    // the next check load the list again, never keeps an old one.
    let version = ready.db.blocklist_version().await?;
    if let Some(cached) = slot.as_mut().filter(|cached| cached.version == version) {
        cached.checked_at = now;
        return Ok(cached.list.clone());
    }
    let hosts = ready.db.blocked_hosts().await?;
    let list = Arc::new(Blocklist::new(hosts.iter().map(|host| &host.pattern)));
    *slot = Some(Cached {
        list: list.clone(),
        version,
        checked_at: now,
    });
    Ok(list)
}

/// Runs a change to the blocked hosts, then drops the blocklist in memory
/// so the next use loads it again. Both run in a task of their own: a
/// request dropped after the change is committed cannot skip the second
/// step and leave redirects going to a blocked host.
async fn change_blocklist<T: Send + 'static>(
    app: &App,
    change: impl Future<Output = Result<T, DbError>> + Send + 'static,
) -> Result<T, DbError> {
    let app = app.clone();
    tokio::spawn(async move {
        let result = change.await;
        *app.inner.blocklist.write().await = None;
        result
    })
    .await
    .unwrap_or(Err(DbError::Failed(String::from(
        "a blocked host change stopped",
    ))))
}

/// A reason as typed: trimmed, at most [`REASON_MAX`] characters, and not
/// empty when `required`.
fn check_reason(reason: &str, required: bool) -> Result<String, String> {
    let reason = reason.trim();
    let length = reason.chars().count();
    if length > REASON_MAX || (required && length == 0) {
        Err(format!(
            "Enter a reason of at most {REASON_MAX} characters."
        ))
    } else {
        Ok(reason.to_string())
    }
}

async fn record(authed: &Authed, action: &str, target: &str) {
    crate::audit::record(
        &authed.ready,
        authed.now,
        Some(&authed.user),
        action,
        Some(target),
        &authed.ip.0,
    )
    .await;
}

fn blocked_host_json(host: &BlockedHost) -> Value {
    json!({
        "id": host.id,
        "pattern": host.pattern,
        "reason": host.reason,
        "created_at": host.created_at,
        "updated_at": host.updated_at,
        "created_by": host.created_by,
        "updated_by": host.updated_by,
        "deleted_at": host.deleted_at,
        "deleted_by": host.deleted_by,
    })
}

fn blocked_hosts_json(hosts: &[BlockedHost]) -> Response {
    let items: Vec<Value> = hosts.iter().map(blocked_host_json).collect();
    Json(json!({ "items": items })).into_response()
}

/// `GET /api/v1/admin/blocked-hosts`: the blocked hosts in force, by
/// pattern.
pub(crate) async fn blocked_hosts(Admin(authed): Admin) -> Result<Response, ApiError> {
    let hosts = authed.ready.db.blocked_hosts().await?;
    Ok(blocked_hosts_json(&hosts))
}

/// `GET /api/v1/admin/blocked-hosts/deleted`: removed ones, most recently
/// removed first.
pub(crate) async fn deleted_blocked_hosts(Admin(authed): Admin) -> Result<Response, ApiError> {
    let hosts = authed.ready.db.deleted_blocked_hosts().await?;
    Ok(blocked_hosts_json(&hosts))
}

#[derive(Deserialize)]
pub(crate) struct Block {
    pattern: String,
    reason: Option<String>,
}

/// `POST /api/v1/admin/blocked-hosts`: blocks a host and its subdomains
/// for new and changed links, and at once for the redirect.
pub(crate) async fn block_host(
    State(app): State<App>,
    Admin(authed): Admin,
    Body(body): Body<Block>,
) -> Result<Response, ApiError> {
    let mut errors = FieldErrors::new();
    let pattern = hywarp_links::check_host_pattern(&body.pattern)
        .map_err(|err| errors.insert("pattern", err))
        .ok();
    let reason = check_reason(body.reason.as_deref().unwrap_or_default(), false)
        .map_err(|err| errors.insert("reason", err))
        .ok();
    let (Some(pattern), Some(reason)) = (pattern, reason) else {
        return Err(ApiError::invalid(errors));
    };
    let (db, change) = (authed.ready.db.clone(), authed.change());
    let created = change_blocklist(&app, async move {
        db.create_blocked_host(&pattern, &reason, &change).await
    })
    .await;
    match created {
        Ok(host) => {
            record(
                &authed,
                "blocked_host.created",
                &format!("blocked_host:{}", host.id),
            )
            .await;
            tracing::info!(
                by = authed.user.id,
                blocked_host_id = host.id,
                "host blocked"
            );
            Ok((StatusCode::CREATED, Json(blocked_host_json(&host))).into_response())
        }
        Err(DbError::Conflict) => Err(ApiError::conflict("That host is blocked already.")),
        Err(err) => Err(err.into()),
    }
}

/// `DELETE /api/v1/admin/blocked-hosts/{id}`: a soft removal; the host is
/// allowed again.
pub(crate) async fn unblock_host(
    State(app): State<App>,
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let (db, change) = (authed.ready.db.clone(), authed.change());
    let deleted = change_blocklist(
        &app,
        async move { db.delete_blocked_host(id, &change).await },
    )
    .await?;
    if !deleted {
        return Err(ApiError::not_found());
    }
    record(
        &authed,
        "blocked_host.deleted",
        &format!("blocked_host:{id}"),
    )
    .await;
    tracing::info!(by = authed.user.id, blocked_host_id = id, "host unblocked");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/v1/admin/blocked-hosts/{id}/restore`: blocks a removed host
/// again.
pub(crate) async fn restore_blocked_host(
    State(app): State<App>,
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let (db, change) = (authed.ready.db.clone(), authed.change());
    let restored = change_blocklist(
        &app,
        async move { db.restore_blocked_host(id, &change).await },
    )
    .await;
    match restored {
        Ok(Some(host)) => {
            record(
                &authed,
                "blocked_host.restored",
                &format!("blocked_host:{id}"),
            )
            .await;
            tracing::info!(
                by = authed.user.id,
                blocked_host_id = id,
                "host blocked again"
            );
            Ok(Json(blocked_host_json(&host)).into_response())
        }
        Ok(None) => Err(ApiError::not_found()),
        Err(DbError::Conflict) => Err(ApiError::conflict("That host is blocked already.")),
        Err(err) => Err(err.into()),
    }
}

/// `GET /api/v1/admin/blocked-hosts/{id}/history`: every version, oldest
/// first.
pub(crate) async fn blocked_host_history(
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let versions = authed.ready.db.blocked_host_history(id).await?;
    if versions.is_empty() {
        return Err(ApiError::not_found());
    }
    let items: Vec<Value> = versions
        .iter()
        .map(|v| {
            json!({
                "version": v.version,
                "change": v.change_type,
                "changed_at": v.changed_at,
                "changed_by": v.changed_by,
                "pattern": v.pattern,
                "reason": v.reason,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}

fn takedown_json(takedown: &Takedown) -> Value {
    json!({
        "id": takedown.id,
        "link_id": takedown.link_id,
        "slug": takedown.slug,
        "target_url": takedown.target_url,
        "workspace_name": takedown.workspace_name,
        "reason": takedown.reason,
        "created_at": takedown.created_at,
        "updated_at": takedown.updated_at,
        "created_by": takedown.created_by,
        "updated_by": takedown.updated_by,
        "lifted_at": takedown.deleted_at,
        "lifted_by": takedown.deleted_by,
    })
}

fn takedowns_json(takedowns: &[Takedown]) -> Response {
    let items: Vec<Value> = takedowns.iter().map(takedown_json).collect();
    Json(json!({ "items": items })).into_response()
}

/// `GET /api/v1/admin/takedowns`: the takedowns in force, newest first.
pub(crate) async fn takedowns(Admin(authed): Admin) -> Result<Response, ApiError> {
    let takedowns = authed.ready.db.takedowns().await?;
    Ok(takedowns_json(&takedowns))
}

/// `GET /api/v1/admin/takedowns/lifted`: lifted ones, most recently lifted
/// first.
pub(crate) async fn lifted_takedowns(Admin(authed): Admin) -> Result<Response, ApiError> {
    let takedowns = authed.ready.db.lifted_takedowns().await?;
    Ok(takedowns_json(&takedowns))
}

#[derive(Deserialize)]
pub(crate) struct TakeDown {
    slug: String,
    reason: String,
}

/// `POST /api/v1/admin/takedowns`: takes down the live link with this slug,
/// in whatever workspace; it answers `410` from then on.
pub(crate) async fn take_down(
    Admin(authed): Admin,
    Body(body): Body<TakeDown>,
) -> Result<Response, ApiError> {
    let mut errors = FieldErrors::new();
    let slug = hywarp_links::check_slug(&body.slug)
        .map_err(|err| errors.insert("slug", err))
        .ok();
    let reason = check_reason(&body.reason, true)
        .map_err(|err| errors.insert("reason", err))
        .ok();
    let (Some(slug), Some(reason)) = (slug, reason) else {
        return Err(ApiError::invalid(errors));
    };
    match authed
        .ready
        .db
        .create_takedown(&slug, &reason, &authed.change())
        .await
    {
        Ok(Some(takedown)) => {
            record(
                &authed,
                "takedown.created",
                &format!("takedown:{}", takedown.id),
            )
            .await;
            tracing::info!(
                by = authed.user.id,
                takedown_id = takedown.id,
                link_id = takedown.link_id,
                "link taken down"
            );
            Ok((StatusCode::CREATED, Json(takedown_json(&takedown))).into_response())
        }
        Ok(None) => Err(ApiError::field("slug", "No live link has this slug.")),
        Err(DbError::Conflict) => Err(ApiError::conflict("That link is taken down already.")),
        Err(err) => Err(err.into()),
    }
}

/// `DELETE /api/v1/admin/takedowns/{id}`: lifts a takedown; the link
/// redirects again.
pub(crate) async fn lift(Admin(authed): Admin, Path(id): Path<i64>) -> Result<Response, ApiError> {
    if !authed.ready.db.lift_takedown(id, &authed.change()).await? {
        return Err(ApiError::not_found());
    }
    record(&authed, "takedown.lifted", &format!("takedown:{id}")).await;
    tracing::info!(by = authed.user.id, takedown_id = id, "takedown lifted");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/v1/admin/takedowns/{id}/restore`: puts a lifted takedown back
/// in force.
pub(crate) async fn restore_takedown(
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    match authed.ready.db.restore_takedown(id, &authed.change()).await {
        Ok(Some(takedown)) => {
            record(&authed, "takedown.restored", &format!("takedown:{id}")).await;
            tracing::info!(by = authed.user.id, takedown_id = id, "takedown restored");
            Ok(Json(takedown_json(&takedown)).into_response())
        }
        Ok(None) => Err(ApiError::not_found()),
        Err(DbError::Conflict) => Err(ApiError::conflict("That link is taken down already.")),
        Err(err) => Err(err.into()),
    }
}

/// `GET /api/v1/admin/takedowns/{id}/history`: every version, oldest first.
pub(crate) async fn takedown_history(
    Admin(authed): Admin,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let versions = authed.ready.db.takedown_history(id).await?;
    if versions.is_empty() {
        return Err(ApiError::not_found());
    }
    let items: Vec<Value> = versions
        .iter()
        .map(|v| {
            json!({
                "version": v.version,
                "change": v.change_type,
                "changed_at": v.changed_at,
                "changed_by": v.changed_by,
                "link_id": v.link_id,
                "slug": v.slug,
                "target_url": v.target_url,
                "reason": v.reason,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items })).into_response())
}
