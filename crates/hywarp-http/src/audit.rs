// SPDX-License-Identifier: AGPL-3.0-or-later

//! The audit log: what happened, by whom, from where (docs/API.md).

use axum::Json;
use axum::extract::Query;
use axum::response::{IntoResponse, Response};
use hywarp_db::{NewEvent, User};
use serde_json::json;

use crate::users::Page;
use crate::{Admin, ApiError, Ready};

/// Records an event. A failure is logged, not answered: the action itself
/// already happened.
pub(crate) async fn record(
    ready: &Ready,
    at: i64,
    actor: Option<&User>,
    action: &str,
    target: Option<&str>,
    ip: &str,
) {
    let event = NewEvent {
        at,
        actor,
        action,
        target,
        ip: Some(ip),
    };
    if let Err(err) = ready.db.record_event(&event).await {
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
