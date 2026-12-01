// SPDX-License-Identifier: AGPL-3.0-or-later

//! The audit log: what happened, by whom, from where (docs/API.md).

use axum::Json;
use axum::extract::Query;
use axum::response::{IntoResponse, Response};
use hywarp_db::{NewEvent, User};
use serde_json::json;

use crate::users::Page;
use crate::{Actor, Admin, ApiError, Ready, Who};

/// Where an event happened: the workspace whose admins and owners read
/// it in their own log, and a few words on its target as it was then.
#[derive(Clone, Copy)]
pub(crate) struct Scope<'a> {
    pub(crate) workspace_id: i64,
    pub(crate) detail: Option<&'a str>,
}

/// Records an event of no workspace. A failure is logged, not answered:
/// the action itself already happened.
pub(crate) async fn record(
    ready: &Ready,
    at: i64,
    actor: Option<&User>,
    action: &str,
    target: Option<&str>,
    ip: &str,
) {
    write(ready, at, actor, action, target, ip, None).await;
}

/// Records what `actor` did in a workspace.
pub(crate) async fn record_in(actor: &Actor, scope: Scope<'_>, action: &str, target: &str) {
    record_as(actor, Some(scope), action, target).await;
}

/// Records what `actor` did, in a workspace when `scope` names one. An
/// organization token's event names the token, never a person
/// (docs/adr/0026-organization-tokens.md).
pub(crate) async fn record_as(actor: &Actor, scope: Option<Scope<'_>>, action: &str, target: &str) {
    let (user, token) = match &actor.who {
        Who::User(user) => (Some(user), None),
        Who::Token(token) => (None, Some((token.id, token.name.as_str()))),
    };
    let event = NewEvent {
        at: actor.now,
        actor: user,
        token,
        action,
        target: Some(target),
        ip: Some(&actor.ip.0),
        workspace_id: scope.map(|scope| scope.workspace_id),
        detail: scope.and_then(|scope| scope.detail),
    };
    save(&actor.ready, &event).await;
}

/// Records an event, in a workspace when `scope` names one.
pub(crate) async fn write(
    ready: &Ready,
    at: i64,
    actor: Option<&User>,
    action: &str,
    target: Option<&str>,
    ip: &str,
    scope: Option<Scope<'_>>,
) {
    let event = NewEvent {
        at,
        actor,
        token: None,
        action,
        target,
        ip: Some(ip),
        workspace_id: scope.map(|scope| scope.workspace_id),
        detail: scope.and_then(|scope| scope.detail),
    };
    save(ready, &event).await;
}

async fn save(ready: &Ready, event: &NewEvent<'_>) {
    if let Err(err) = ready.db.record_event(event).await {
        let action = event.action;
        tracing::warn!(%err, action, "audit event not recorded");
    }
}

/// `GET /api/v1/audit`: events, newest first.
pub(crate) async fn list(
    Admin(authed): Admin,
    Query(page): Query<Page>,
) -> Result<Response, ApiError> {
    let (per_page, number) = page.resolve();
    let (events, total) = authed
        .ready
        .db
        .list_events(per_page, (number - 1) * per_page)
        .await?;
    let items: Vec<_> = events
        .iter()
        .map(|e| {
            json!({
                "id": e.id,
                "created_at": e.created_at,
                "created_by": e.created_by,
                "created_by_email": e.created_by_email,
                "token_name": e.token_name,
                "action": e.action,
                "target": e.target,
                "ip": e.ip,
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
