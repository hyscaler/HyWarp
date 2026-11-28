// SPDX-License-Identifier: AGPL-3.0-or-later

//! Workspaces, short links and the public redirect (docs/API.md,
//! docs/adr/0011-organizations.md).
//!
//! Every handler finds the caller's role in the workspace first. A
//! workspace the caller is not a member of answers `404`, as if it did not
//! exist; site admins are no exception.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use hywarp_config::PublicUrl;
use hywarp_db::{
    DayClicks, DbError, Link, LinkPatch, LinkVersion, NewLink, Workspace, WorkspaceRole,
};
use hywarp_links::Blocklist;
use hywarp_setup::FieldErrors;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::click_queue::Pending;
use crate::users::Page;
use crate::{ApiError, App, Authed, Body, Ready};

/// Longest title, in characters.
const TITLE_MAX: usize = 200;

/// Generated slugs tried before giving up. With 32^7 slugs a second try is
/// already rare.
const ATTEMPTS: usize = 3;

pub(crate) fn workspace_json(workspace: &Workspace) -> Value {
    json!({
        "id": workspace.id,
        "kind": workspace.kind.as_str(),
        "name": workspace.name,
        "slug": workspace.slug,
        "role": workspace.role.as_str(),
        "created_at": workspace.created_at,
    })
}

/// A link as `authed` sees it in `role`. A takedown in force shows to
/// every member; its reason only to those who may change the link: its
/// creator, and the workspace's admins and owners
/// (docs/adr/0016-abuse-controls.md).
fn link_json(authed: &Authed, role: WorkspaceRole, link: &Link) -> Value {
    let ready = &authed.ready;
    let takedown = link.taken_down_at.map(|at| {
        let reason = role
            .can_change(link.created_by, authed.user.id)
            .then_some(link.takedown_reason.as_deref())
            .flatten();
        json!({ "taken_down_at": at, "reason": reason })
    });
    json!({
        "id": link.id,
        "workspace_id": link.workspace_id,
        "slug": link.slug,
        "short_url": format!("{}/{}", ready.config.server.link_base(), link.slug),
        "target_url": link.target_url,
        "title": link.title,
        "created_at": link.created_at,
        "updated_at": link.updated_at,
        "created_by": link.created_by,
        "updated_by": link.updated_by,
        "deleted_at": link.deleted_at,
        "deleted_by": link.deleted_by,
        "clicks": link.clicks,
        "takedown": takedown,
    })
}

fn version_json(version: &LinkVersion) -> Value {
    json!({
        "version": version.version,
        "change": version.change_type,
        "changed_at": version.changed_at,
        "changed_by": version.changed_by,
        "slug": version.slug,
        "target_url": version.target_url,
        "title": version.title,
    })
}

fn page_json(
    authed: &Authed,
    role: WorkspaceRole,
    links: &[Link],
    total: i64,
    number: i64,
    per_page: i64,
) -> Response {
    let items: Vec<Value> = links
        .iter()
        .map(|link| link_json(authed, role, link))
        .collect();
    Json(json!({
        "items": items,
        "total": total,
        "page": number,
        "per_page": per_page,
    }))
    .into_response()
}

/// The caller's role in a workspace; `404` when they are not a member.
async fn role_in(authed: &Authed, workspace_id: i64) -> Result<WorkspaceRole, ApiError> {
    authed
        .ready
        .db
        .workspace_role(workspace_id, authed.user.id)
        .await?
        .ok_or_else(ApiError::not_found)
}

/// A link and the caller's role in its workspace; `404` when there is no
/// such link, or it is in a workspace they are not a member of, or its
/// state is not `deleted`.
async fn find(authed: &Authed, id: i64, deleted: bool) -> Result<(Link, WorkspaceRole), ApiError> {
    let link = authed
        .ready
        .db
        .link(id)
        .await?
        .filter(|link| link.deleted_at.is_some() == deleted)
        .ok_or_else(ApiError::not_found)?;
    let role = role_in(authed, link.workspace_id).await?;
    Ok((link, role))
}

/// `403` unless the caller may change `link` in `role`; `409` while a
/// takedown is in force on it, which only a site admin lifts.
fn may_change(authed: &Authed, link: &Link, role: WorkspaceRole) -> Result<(), ApiError> {
    if !role.can_change(link.created_by, authed.user.id) {
        Err(ApiError::forbidden(
            "You can change only the links you created.",
        ))
    } else if link.taken_down_at.is_some() {
        Err(ApiError::conflict(
            "A site admin took this link down. It cannot be changed until the takedown is lifted.",
        ))
    } else {
        Ok(())
    }
}

async fn record(authed: &Authed, action: &str, id: i64) {
    let target = format!("link:{id}");
    crate::audit::record(
        &authed.ready,
        authed.now,
        Some(&authed.user),
        action,
        Some(&target),
        &authed.ip.0,
    )
    .await;
}

/// A link's fields as sent, checked; `None` for a field not sent.
struct Checked {
    slug: Option<String>,
    target_url: Option<String>,
    title: Option<String>,
}

/// Checks the fields sent. An empty slug counts as not sent: one is
/// generated, or the slug stays as it is.
fn check(
    ready: &Ready,
    blocklist: &Blocklist,
    slug: Option<&str>,
    target_url: Option<&str>,
    title: Option<&str>,
) -> Result<Checked, ApiError> {
    let mut errors = FieldErrors::new();
    let server = &ready.config.server;
    let own: Vec<&str> = std::iter::once(server.public_url.as_str())
        .chain(server.short_url.as_ref().map(PublicUrl::as_str))
        .map(hywarp_links::public_host)
        .collect();
    let slug = slug
        .filter(|slug| !slug.trim().is_empty())
        .and_then(|slug| {
            hywarp_links::check_slug(slug)
                .map_err(|err| errors.insert("slug", err))
                .ok()
        });
    let target_url = target_url.and_then(|target| {
        hywarp_links::check_target(target, &own)
            .map_err(|err| errors.insert("target_url", err))
            .ok()
    });
    let title = title.and_then(|title| {
        let title = title.trim();
        if title.chars().count() > TITLE_MAX {
            errors.insert("title", format!("must be at most {TITLE_MAX} characters"));
            None
        } else {
            Some(title.to_string())
        }
    });
    let blocked = target_url
        .as_deref()
        .is_some_and(|target| blocklist.blocks(target));
    if !errors.is_empty() {
        Err(ApiError::invalid(errors))
    } else if blocked {
        Err(ApiError {
            detail: "That destination is blocked.".into(),
            ..ApiError::field("target_url", "is blocked")
        })
    } else {
        Ok(Checked {
            slug,
            target_url,
            title,
        })
    }
}

/// `GET /api/v1/workspaces`: the caller's workspaces and their role in
/// each, the personal one first.
pub(crate) async fn workspaces(authed: Authed) -> Result<Response, ApiError> {
    let workspaces = authed.ready.db.workspaces(authed.user.id).await?;
    let items: Vec<Value> = workspaces.iter().map(workspace_json).collect();
    Ok(Json(json!({ "items": items })).into_response())
}

#[derive(Deserialize)]
pub(crate) struct ListQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    q: Option<String>,
}

/// `GET /api/v1/workspaces/{id}/links?q=&page=&per_page=`: live links,
/// newest first, for every member.
pub(crate) async fn list(
    authed: Authed,
    Path(workspace_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> Result<Response, ApiError> {
    let role = role_in(&authed, workspace_id).await?;
    let (per_page, number) = Page {
        page: query.page,
        per_page: query.per_page,
    }
    .resolve();
    let (links, total) = authed
        .ready
        .db
        .list_links(
            workspace_id,
            query.q.as_deref(),
            per_page,
            (number - 1) * per_page,
        )
        .await?;
    Ok(page_json(&authed, role, &links, total, number, per_page))
}

/// `GET /api/v1/workspaces/{id}/links/deleted`: deleted links, for admins
/// and owners of the workspace.
pub(crate) async fn deleted(
    authed: Authed,
    Path(workspace_id): Path<i64>,
    Query(page): Query<Page>,
) -> Result<Response, ApiError> {
    let role = role_in(&authed, workspace_id).await?;
    if !role.can_change_any() {
        return Err(ApiError::forbidden(
            "Only admins and owners see deleted links.",
        ));
    }
    let (per_page, number) = page.resolve();
    let (links, total) = authed
        .ready
        .db
        .list_deleted_links(workspace_id, per_page, (number - 1) * per_page)
        .await?;
    Ok(page_json(&authed, role, &links, total, number, per_page))
}

#[derive(Deserialize)]
pub(crate) struct Create {
    target_url: String,
    slug: Option<String>,
    title: Option<String>,
}

/// `POST /api/v1/workspaces/{id}/links`: a new link, with the slug sent or
/// a generated one. Not for viewers.
pub(crate) async fn create(
    State(app): State<App>,
    authed: Authed,
    Path(workspace_id): Path<i64>,
    Body(body): Body<Create>,
) -> Result<Response, ApiError> {
    let role = role_in(&authed, workspace_id).await?;
    if !role.can_create() {
        return Err(ApiError::forbidden("Viewers cannot create links."));
    }
    let Checked {
        slug,
        target_url,
        title,
    } = check(
        &authed.ready,
        &*crate::abuse::blocklist(&app, &authed.ready).await?,
        body.slug.as_deref(),
        Some(&body.target_url),
        body.title.as_deref(),
    )?;
    let target_url = target_url.unwrap_or_default();
    let title = title.unwrap_or_default();
    let key = format!("link:{}", authed.user.id);
    {
        let mut limiter = app.inner.link_limiter.lock().await;
        limiter
            .check(&key, authed.ready.config.link_create_per_hour, authed.now)
            .map_err(ApiError::too_many)?;
        limiter.fail(&key, authed.now);
    }
    let link = insert(&app, &authed, workspace_id, slug, &target_url, &title).await?;
    record(&authed, "link.created", link.id).await;
    tracing::info!(
        by = authed.user.id,
        link_id = link.id,
        workspace_id,
        "link created"
    );
    Ok((StatusCode::CREATED, Json(link_json(&authed, role, &link))).into_response())
}

/// Inserts a link with `slug`, or with a generated slug that is free.
async fn insert(
    app: &App,
    authed: &Authed,
    workspace_id: i64,
    slug: Option<String>,
    target_url: &str,
    title: &str,
) -> Result<Link, ApiError> {
    for _ in 0..ATTEMPTS {
        let candidate = match &slug {
            Some(slug) => slug.clone(),
            None => hywarp_links::generate_slug(&app.random()?),
        };
        let created = authed
            .ready
            .db
            .create_link(&NewLink {
                workspace_id,
                slug: &candidate,
                target_url,
                title,
                change: authed.change(),
            })
            .await;
        match created {
            Ok(link) => return Ok(link),
            Err(DbError::Conflict) if slug.is_some() => {
                return Err(ApiError::field("slug", "is taken, choose another"));
            }
            Err(DbError::Conflict) => {}
            Err(err) => return Err(err.into()),
        }
    }
    Err(ApiError::internal("no free generated slug"))
}

/// `GET /api/v1/links/{id}`: a live link, for every member.
pub(crate) async fn get_one(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (link, role) = find(&authed, id, false).await?;
    Ok(Json(link_json(&authed, role, &link)).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Update {
    slug: Option<String>,
    target_url: Option<String>,
    title: Option<String>,
}

/// `PATCH /api/v1/links/{id}`: by its creator, or an admin or owner. An
/// empty slug leaves the slug as it is.
pub(crate) async fn update(
    State(app): State<App>,
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<Update>,
) -> Result<Response, ApiError> {
    let (link, role) = find(&authed, id, false).await?;
    may_change(&authed, &link, role)?;
    let Checked {
        slug,
        target_url,
        title,
    } = check(
        &authed.ready,
        &*crate::abuse::blocklist(&app, &authed.ready).await?,
        body.slug.as_deref(),
        body.target_url.as_deref(),
        body.title.as_deref(),
    )?;
    let patch = LinkPatch {
        slug: slug.as_deref(),
        target_url: target_url.as_deref(),
        title: title.as_deref(),
    };
    match authed
        .ready
        .db
        .update_link(id, &patch, &authed.change())
        .await
    {
        Ok(Some(link)) => {
            record(&authed, "link.updated", id).await;
            tracing::info!(by = authed.user.id, link_id = id, "link updated");
            Ok(Json(link_json(&authed, role, &link)).into_response())
        }
        // Deleted in the meantime.
        Ok(None) => Err(ApiError::not_found()),
        Err(DbError::Conflict) => Err(ApiError::field("slug", "is taken, choose another")),
        Err(err) => Err(err.into()),
    }
}

/// `DELETE /api/v1/links/{id}`: a soft delete, by its creator, or an admin
/// or owner. The slug is free again until the link is restored.
pub(crate) async fn delete(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (link, role) = find(&authed, id, false).await?;
    may_change(&authed, &link, role)?;
    if !authed.ready.db.delete_link(id, &authed.change()).await? {
        return Err(ApiError::not_found());
    }
    record(&authed, "link.deleted", id).await;
    tracing::info!(by = authed.user.id, link_id = id, "link deleted");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/v1/links/{id}/restore`: by its creator, or an admin or
/// owner.
pub(crate) async fn restore(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (link, role) = find(&authed, id, true).await?;
    may_change(&authed, &link, role)?;
    match authed.ready.db.restore_link(id, &authed.change()).await {
        Ok(Some(link)) => {
            record(&authed, "link.restored", id).await;
            tracing::info!(by = authed.user.id, link_id = id, "link restored");
            Ok(Json(link_json(&authed, role, &link)).into_response())
        }
        // Restored in the meantime.
        Ok(None) => Err(ApiError::not_found()),
        Err(DbError::Conflict) => Err(ApiError::conflict(
            "Another link has taken its slug since. Change that one first.",
        )),
        Err(err) => Err(err.into()),
    }
}

/// `GET /api/v1/links/{id}/history`: every version of a link, live or
/// deleted, for every member.
pub(crate) async fn history(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let link = authed
        .ready
        .db
        .link(id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    role_in(&authed, link.workspace_id).await?;
    let versions = authed.ready.db.link_history(id).await?;
    let items: Vec<Value> = versions.iter().map(version_json).collect();
    Ok(Json(json!({ "items": items })).into_response())
}

/// Days of statistics answered when none are asked for.
const STATS_DAYS: i64 = 30;

/// Most days of statistics one request may ask for.
const STATS_DAYS_MAX: i64 = 366;

/// Referrer hosts listed in the statistics.
const TOP_REFERRERS: i64 = 10;

#[derive(Deserialize)]
pub(crate) struct StatsQuery {
    days: Option<i64>,
}

/// `GET /api/v1/links/{id}/stats?days=`: a link's clicks, live or deleted,
/// for every member: the total, and per UTC day and top referrer hosts
/// over the last `days` days (30 by default, at most 366), today included.
pub(crate) async fn stats(
    authed: Authed,
    Path(id): Path<i64>,
    Query(query): Query<StatsQuery>,
) -> Result<Response, ApiError> {
    let link = authed
        .ready
        .db
        .link(id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    role_in(&authed, link.workspace_id).await?;
    let days = query.days.unwrap_or(STATS_DAYS).clamp(1, STATS_DAYS_MAX);
    let to = hywarp_links::day_of(authed.now);
    let from = to - (days - 1);
    let counted: HashMap<i64, DayClicks> = authed
        .ready
        .db
        .clicks_per_day(id, from, to)
        .await?
        .into_iter()
        .map(|row| (row.day, row))
        .collect();
    let referrers = authed
        .ready
        .db
        .top_referrers(id, from, to, TOP_REFERRERS)
        .await?;
    let series: Vec<Value> = (from..=to)
        .map(|day| {
            let (clicks, bots) = counted.get(&day).map_or((0, 0), |c| (c.clicks, c.bots));
            json!({ "day": hywarp_links::day_label(day), "clicks": clicks, "bots": bots })
        })
        .collect();
    let referrers: Vec<Value> = referrers
        .iter()
        .map(|r| json!({ "host": r.host, "clicks": r.clicks }))
        .collect();
    Ok(Json(json!({
        "link_id": id,
        "total": link.clicks,
        "from": hywarp_links::day_label(from),
        "to": hywarp_links::day_label(to),
        "range_clicks": counted.values().map(|c| c.clicks).sum::<i64>(),
        "range_bots": counted.values().map(|c| c.bots).sum::<i64>(),
        "series": series,
        "referrers": referrers,
    }))
    .into_response())
}

/// Every path outside the API: a short link's redirect, or the frontend.
/// Only a `GET` or `HEAD` of a single path segment that could be a slug
/// reaches the database; reserved names and files never do.
pub(crate) async fn redirect_or_asset(State(app): State<App>, req: Request) -> Response {
    let on_short_host = req.extensions().get::<OnShortHost>().is_some();
    let slug = matches!(*req.method(), Method::GET | Method::HEAD)
        .then(|| req.uri().path().strip_prefix('/'))
        .flatten()
        .filter(|slug| hywarp_links::check_slug(slug).is_ok())
        .map(str::to_string);
    // The short host has no frontend: what is not a redirect is not found.
    let other = |req: Request| async move {
        if on_short_host {
            ApiError::not_found().into_response()
        } else {
            crate::assets::serve(req).await
        }
    };
    let Some(slug) = slug else {
        return other(req).await;
    };
    let Ok(ready) = app.ready_state().await else {
        // Setup mode: no links yet.
        return other(req).await;
    };
    match ready.db.link_target(&slug).await {
        Ok(Some((_, _, true))) => gone(),
        Ok(Some((link_id, target, false))) => {
            match crate::abuse::blocklist(&app, &ready).await {
                Ok(blocklist) if blocklist.blocks(&target) => return gone(),
                Ok(_) => {}
                Err(err) => return err.into_response(),
            }
            app.inner.metrics.lock().await.redirected();
            // A `HEAD` asks what a `GET` would answer; nobody was sent.
            if req.method() == Method::GET {
                count_click(&app, ready, link_id, req.headers()).await;
            }
            redirect(&target)
        }
        Ok(None) => other(req).await,
        Err(err) => ApiError::from(err).into_response(),
    }
}

/// `410 Gone` for a link that may not redirect: taken down by a site
/// admin, or pointing at a blocked host (docs/adr/0016-abuse-controls.md).
/// The target is never shown, and nothing is counted.
fn gone() -> Response {
    const PAGE: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
        <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
        <title>Link unavailable</title></head><body style=\"font-family: system-ui, \
        sans-serif; max-width: 32rem; margin: 4rem auto; padding: 0 1rem\">\
        <h1>This link is unavailable</h1>\
        <p>It was disabled for breaking the rules of this service.</p></body></html>";
    (
        StatusCode::GONE,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        PAGE,
    )
        .into_response()
}

/// Marks a request that came in on the short host and may only redirect.
#[derive(Clone, Copy)]
struct OnShortHost;

/// On the short host (`SHORT_URL`, ADR 0014) only `/healthz` and a single
/// path segment that could be a slug get through, `GET` or `HEAD`; the
/// dashboard, the API and every asset answer `404` there, so no cookie and
/// no application lives on that domain. Other hosts pass untouched.
pub(crate) async fn short_host(State(app): State<App>, mut req: Request, next: Next) -> Response {
    let short = match app.ready_state().await {
        Ok(ready) => ready
            .config
            .server
            .short_url
            .as_ref()
            .map(|url| url.host().to_string()),
        Err(_) => None,
    };
    let Some(short) = short else {
        return next.run(req).await;
    };
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .or_else(|| req.uri().authority().map(|authority| authority.as_str()))
        .map(hywarp_links::public_host);
    if !host.is_some_and(|host| host.eq_ignore_ascii_case(&short)) {
        return next.run(req).await;
    }
    let path = req.uri().path();
    let read = matches!(*req.method(), Method::GET | Method::HEAD);
    let health = path == "/healthz";
    let slug = path
        .strip_prefix('/')
        .is_some_and(|slug| hywarp_links::check_slug(slug).is_ok());
    if !read || !(health || slug) {
        return ApiError::not_found().into_response();
    }
    req.extensions_mut().insert(OnShortHost);
    next.run(req).await
}

/// Queues a click for the background worker, so the redirect never waits
/// for it. Only the referrer's host and whether the visitor looks like a
/// program are kept (docs/adr/0013-click-statistics.md).
async fn count_click(app: &App, ready: Ready, link_id: i64, headers: &HeaderMap) {
    let text = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    let own = hywarp_links::public_host(ready.config.server.public_url.as_str());
    let host = text(header::REFERER)
        .and_then(|referrer| hywarp_links::referrer_host(referrer, own))
        .unwrap_or_default();
    let bot = text(header::USER_AGENT).is_none_or(hywarp_links::is_bot);
    let pending = Pending {
        ready,
        link_id,
        at: app.now(),
        host,
        bot,
    };
    app.inner.clicks.count(pending).await;
}

/// `302` to `target`, never cached, so a changed target takes effect at
/// once.
fn redirect(target: &str) -> Response {
    match HeaderValue::from_str(target) {
        Ok(location) => (
            StatusCode::FOUND,
            [
                (header::LOCATION, location),
                (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            ],
        )
            .into_response(),
        Err(err) => ApiError::internal(format!("stored target is not a header value: {err}"))
            .into_response(),
    }
}
