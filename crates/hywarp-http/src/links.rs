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
    DayClicks, DbError, Link, LinkDefaults, LinkPatch, LinkTarget, LinkVersion, NewLink, Workspace,
    WorkspaceRole,
};
use hywarp_links::Blocklist;
use hywarp_setup::FieldErrors;

/// What a link slug that is already in use is answered with.
pub(crate) const SLUG_TAKEN: &str = "This slug is taken. Choose another.";
/// What an expiry that is not in the future is answered with.
pub(crate) const NOT_IN_FUTURE: &str = "Choose a time in the future.";
const DESTINATION_BLOCKED: &str = "This destination is blocked. Choose another.";
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::click_queue::{Detail, Pending};
use crate::users::Page;
use crate::{Actor, ApiError, App, Authed, Body, Ready};

/// Longest default expiry of an organization, in days
/// (docs/adr/0025-link-defaults.md).
pub(crate) const EXPIRY_DAYS_MAX: i64 = 3650;

/// What a Member who sends a slug is told when their organization lets
/// only Admins and Owners choose slugs.
pub(crate) const SLUGS_FOR_ADMINS: &str =
    "Your organization lets only admins and owners choose slugs. Leave the slug empty to get one.";

/// Longest title, in characters.
const TITLE_MAX: usize = 200;

/// Generated slugs tried before giving up. With 32^7 slugs a second try is
/// already rare.
pub(crate) const ATTEMPTS: usize = 3;

pub(crate) fn workspace_json(workspace: &Workspace) -> Value {
    json!({
        "id": workspace.id,
        "kind": workspace.kind.as_str(),
        "name": workspace.name,
        "slug": workspace.slug,
        "role": workspace.role.as_str(),
        "created_at": workspace.created_at,
        "description": workspace.description,
        "logo": workspace
            .logo_hash
            .as_deref()
            .map(|hash| crate::organizations::logo_path(workspace.id, hash)),
        "link_defaults": workspace.link_defaults.map(|defaults| json!({
            "expiry_days": defaults.expiry_days,
            "mobile_only": defaults.mobile_only,
            "members_custom_slugs": defaults.members_custom_slugs,
        })),
    })
}

/// A link as `authed` sees it in `role`. A takedown in force shows to
/// every member; its reason only to those who may change the link: its
/// creator, and the workspace's admins and owners
/// (docs/adr/0016-abuse-controls.md). Its status is `blocked` while
/// `blocklist` blocks its target.
fn link_json(
    authed: &Actor,
    role: WorkspaceRole,
    blocklist: &Blocklist,
    link: &Link,
    tags: &[String],
) -> Value {
    let ready = &authed.ready;
    let status = hywarp_links::link_status(
        link.taken_down_at,
        blocklist.blocks(&link.target_url),
        link.expires_at,
        link.disabled_at,
        authed.now,
    );
    let takedown = link.taken_down_at.map(|at| {
        let reason = role
            .can_change(link.created_by, authed.id())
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
        "expires_at": link.expires_at,
        "disabled": link.disabled_at.is_some(),
        "mobile_only": link.mobile_only.0,
        "status": status.as_str(),
        "clicks": link.clicks,
        "tags": tags,
        "takedown": takedown,
    })
}

/// A link as JSON with the names of its tags.
async fn tagged_json(
    app: &App,
    authed: &Actor,
    role: WorkspaceRole,
    link: &Link,
) -> Result<Value, ApiError> {
    let blocklist = crate::abuse::blocklist(app, &authed.ready).await?;
    let tags = authed.ready.db.link_tag_names(link.id).await?;
    Ok(link_json(authed, role, &blocklist, link, &tags))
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
        "expires_at": version.expires_at,
        "disabled": version.disabled_at.is_some(),
        "mobile_only": version.mobile_only.0,
        "tags": version.tags.lines().collect::<Vec<_>>(),
    })
}

/// A page of links as JSON, with the tag names of the links on it, read
/// by their IDs so a link written meanwhile cannot shift them.
async fn page_json(
    app: &App,
    authed: &Actor,
    (workspace_id, role): (i64, WorkspaceRole),
    (links, total): (Vec<Link>, i64),
    (number, per_page): (i64, i64),
) -> Result<Response, ApiError> {
    let blocklist = crate::abuse::blocklist(app, &authed.ready).await?;
    let ids: Vec<i64> = links.iter().map(|link| link.id).collect();
    let tags = authed.ready.db.tag_names_of(workspace_id, &ids).await?;
    let items: Vec<Value> = links
        .iter()
        .map(|link| {
            let names = tags.get(&link.id).map_or(&[][..], Vec::as_slice);
            link_json(authed, role, &blocklist, link, names)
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

/// The caller's role in a workspace; `404` when they are not a member.
pub(crate) async fn role_in(authed: &Actor, workspace_id: i64) -> Result<WorkspaceRole, ApiError> {
    authed.role_in(workspace_id).await
}

/// A link and the caller's role in its workspace; `404` when there is no
/// such link, or it is in a workspace they are not a member of, or its
/// state is not `deleted`.
async fn find(authed: &Actor, id: i64, deleted: bool) -> Result<(Link, WorkspaceRole), ApiError> {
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

/// `403` unless the caller may change `link` in `role`.
fn may_change(authed: &Actor, link: &Link, role: WorkspaceRole) -> Result<(), ApiError> {
    if role.can_change(link.created_by, authed.id()) {
        Ok(())
    } else {
        Err(ApiError::forbidden(
            "You can change only the links you created.",
        ))
    }
}

/// Why a write changed no link: `409` while a takedown is in force on it,
/// which only a site admin lifts (the writes refuse such a link in the same
/// statement, so a takedown landing after the checks still holds,
/// docs/adr/0016-abuse-controls.md); `404` when it was deleted or restored
/// in the meantime.
async fn unwritten(authed: &Actor, id: i64) -> ApiError {
    match authed.ready.db.link(id).await {
        Ok(Some(link)) if link.taken_down_at.is_some() => ApiError::conflict(
            "A site admin took this link down. It cannot be changed until the takedown is lifted.",
        ),
        _ => ApiError::not_found(),
    }
}

pub(crate) async fn record(authed: &Actor, action: &str, link: &Link) {
    let target = format!("link:{}", link.id);
    let scope = crate::audit::Scope {
        workspace_id: link.workspace_id,
        detail: Some(&link.slug),
    };
    crate::audit::record_in(authed, scope, action, &target).await;
}

/// A link's fields as sent, checked; `None` for a field not sent.
pub(crate) struct Checked {
    pub(crate) slug: Option<String>,
    pub(crate) target_url: Option<String>,
    pub(crate) title: Option<String>,
}

/// Checks the fields sent. An empty slug counts as not sent: one is
/// generated, or the slug stays as it is.
pub(crate) fn check(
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
            errors.insert("title", format!("Use at most {TITLE_MAX} characters."));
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
            detail: DESTINATION_BLOCKED.into(),
            ..ApiError::field("target_url", DESTINATION_BLOCKED)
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
    tag: Option<String>,
}

/// `GET /api/v1/workspaces/{id}/links?q=&tag=&page=&per_page=`: live
/// links, newest first, for every member; `tag` keeps the links that have
/// the tag of that name, without regard to case.
pub(crate) async fn list(
    State(app): State<App>,
    authed: Actor,
    Path(workspace_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> Result<Response, ApiError> {
    let role = role_in(&authed, workspace_id).await?;
    let (per_page, number) = Page {
        page: query.page,
        per_page: query.per_page,
    }
    .resolve();
    let offset = (number - 1) * per_page;
    let page = authed
        .ready
        .db
        .list_links(
            workspace_id,
            query.q.as_deref(),
            query.tag.as_deref(),
            per_page,
            offset,
        )
        .await?;
    page_json(
        &app,
        &authed,
        (workspace_id, role),
        page,
        (number, per_page),
    )
    .await
}

/// `GET /api/v1/workspaces/{id}/links/deleted`: deleted links, for admins
/// and owners of the workspace.
pub(crate) async fn deleted(
    State(app): State<App>,
    authed: Actor,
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
    let offset = (number - 1) * per_page;
    let page = authed
        .ready
        .db
        .list_deleted_links(workspace_id, per_page, offset)
        .await?;
    page_json(
        &app,
        &authed,
        (workspace_id, role),
        page,
        (number, per_page),
    )
    .await
}

/// An optional field that may be `null`: `None` when absent, `Some(None)`
/// when `null`, so a patch can tell "leave it" from "clear it".
fn nullable<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<i64>>, D::Error> {
    Option::<i64>::deserialize(deserializer).map(Some)
}

/// The tags sent for a link, checked: `422` on `tags` when one is not a
/// valid name or there are too many.
fn check_tags(tags: &[String]) -> Result<Vec<String>, ApiError> {
    hywarp_links::check_tags(tags).map_err(|err| ApiError::field("tags", err))
}

/// Records the creation of the tags a link write made, as that write
/// reported them.
async fn record_new_tags(authed: &Actor, created: &[i64]) {
    for &id in created {
        crate::tags::record(authed, "tag.created", id).await;
    }
}

/// `422` on `expires_at` unless `expires_at` is in the future at `now`.
fn check_expiry(expires_at: i64, now: i64) -> Result<(), ApiError> {
    if expires_at > now {
        Ok(())
    } else {
        Err(ApiError::field("expires_at", NOT_IN_FUTURE))
    }
}

/// `403` unless `role` may choose a link's slug in a workspace with
/// `defaults`: Admins and Owners always, Members when the organization
/// lets them (docs/adr/0025-link-defaults.md).
pub(crate) fn may_choose_slug(
    role: WorkspaceRole,
    defaults: &LinkDefaults,
) -> Result<(), ApiError> {
    if role.can_change_any() || defaults.members_custom_slugs {
        Ok(())
    } else {
        Err(ApiError::forbidden(SLUGS_FOR_ADMINS))
    }
}

/// The link defaults of a workspace: a personal workspace's are those of
/// a new organization, which change nothing.
pub(crate) async fn defaults_of(
    authed: &Actor,
    workspace_id: i64,
) -> Result<LinkDefaults, ApiError> {
    authed
        .ready
        .db
        .link_defaults(workspace_id)
        .await
        .map(Option::unwrap_or_default)
        .map_err(ApiError::from)
}

#[derive(Deserialize)]
pub(crate) struct Create {
    target_url: String,
    slug: Option<String>,
    title: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    expires_at: Option<Option<i64>>,
    disabled: Option<bool>,
    mobile_only: Option<bool>,
    tags: Option<Vec<String>>,
}

/// `POST /api/v1/workspaces/{id}/links`: a new link, with the slug sent or
/// a generated one, and its tags by name: the ones the workspace does not
/// have yet are created. Not for viewers. An expiry or mobile-only flag
/// left out takes the organization's default; a Member's slug is refused
/// when the organization keeps slugs to Admins and Owners
/// (docs/adr/0025-link-defaults.md).
pub(crate) async fn create(
    State(app): State<App>,
    authed: Actor,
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
    let defaults = defaults_of(&authed, workspace_id).await?;
    if slug.is_some() {
        may_choose_slug(role, &defaults)?;
    }
    let target_url = target_url.unwrap_or_default();
    let title = title.unwrap_or_default();
    let tags = check_tags(body.tags.as_deref().unwrap_or_default())?;
    let expires_at = match body.expires_at {
        Some(sent) => sent,
        None => defaults.expiry_days.map(|days| authed.now + days * 86_400),
    };
    if let Some(expires_at) = body.expires_at.flatten() {
        check_expiry(expires_at, authed.now)?;
    }
    let key = format!("link:{}", authed.id());
    {
        let mut limiter = app.inner.link_limiter.lock().await;
        limiter
            .check(&key, authed.ready.config.link_create_per_hour, authed.now)
            .map_err(ApiError::too_many)?;
        limiter.fail(&key, authed.now);
    }
    let fresh = Fresh {
        target_url: &target_url,
        title: &title,
        expires_at,
        disabled: body.disabled == Some(true),
        mobile_only: body.mobile_only.unwrap_or(defaults.mobile_only),
        tags: &tags,
    };
    let (link, created) = insert(&app, &authed, workspace_id, slug, &fresh).await?;
    record(&authed, "link.created", &link).await;
    record_new_tags(&authed, &created).await;
    let by = authed.id();
    tracing::info!(by, link_id = link.id, workspace_id, "link created");
    Ok((
        StatusCode::CREATED,
        Json(tagged_json(&app, &authed, role, &link).await?),
    )
        .into_response())
}

/// What a new link has besides its workspace and slug, checked.
struct Fresh<'a> {
    target_url: &'a str,
    title: &'a str,
    expires_at: Option<i64>,
    disabled: bool,
    mobile_only: bool,
    tags: &'a [String],
}

/// Inserts a link with `slug`, or with a generated slug that is free; the
/// link and the IDs of the tags it created.
async fn insert(
    app: &App,
    authed: &Actor,
    workspace_id: i64,
    slug: Option<String>,
    fresh: &Fresh<'_>,
) -> Result<(Link, Vec<i64>), ApiError> {
    for _ in 0..ATTEMPTS {
        let candidate = match &slug {
            Some(slug) => slug.clone(),
            None => hywarp_links::generate_slug(&app.random()?),
        };
        let created = authed
            .ready
            .db
            .create_link_and_tags(&NewLink {
                workspace_id,
                slug: &candidate,
                target_url: fresh.target_url,
                title: fresh.title,
                expires_at: fresh.expires_at,
                disabled_at: fresh.disabled.then_some(authed.now),
                mobile_only: fresh.mobile_only,
                tags: fresh.tags,
                change: authed.change(),
            })
            .await;
        match created {
            Ok(written) => return Ok(written),
            Err(DbError::Conflict) if slug.is_some() => {
                return Err(ApiError::field("slug", SLUG_TAKEN));
            }
            Err(DbError::Conflict) => {}
            Err(err) => return Err(err.into()),
        }
    }
    Err(ApiError::internal("no free generated slug"))
}

/// `GET /api/v1/links/{id}`: a live link, for every member.
pub(crate) async fn get_one(
    State(app): State<App>,
    authed: Actor,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let (link, role) = find(&authed, id, false).await?;
    Ok(Json(tagged_json(&app, &authed, role, &link).await?).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Update {
    slug: Option<String>,
    target_url: Option<String>,
    title: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    expires_at: Option<Option<i64>>,
    disabled: Option<bool>,
    mobile_only: Option<bool>,
    tags: Option<Vec<String>>,
}

/// `PATCH /api/v1/links/{id}`: by its creator, or an admin or owner. An
/// empty slug leaves the slug as it is; a `null` `expires_at` clears the
/// expiry, and one that is sent must be in the future unless it is the
/// expiry the link has already. `mobile_only` turns the phone and tablet
/// rule on or off (docs/adr/0021-mobile-only-links.md). `tags` replaces the link's tags: names the
/// workspace does not have yet are created, and leaving it out keeps them.
pub(crate) async fn update(
    State(app): State<App>,
    authed: Actor,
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
    if slug.as_ref().is_some_and(|slug| *slug != link.slug) {
        may_choose_slug(role, &defaults_of(&authed, link.workspace_id).await?)?;
    }
    let tags = body.tags.as_deref().map(check_tags).transpose()?;
    if let Some(expires_at) = body.expires_at.flatten()
        && link.expires_at != Some(expires_at)
    {
        check_expiry(expires_at, authed.now)?;
    }
    let patch = LinkPatch {
        slug: slug.as_deref(),
        target_url: target_url.as_deref(),
        title: title.as_deref(),
        expires_at: body.expires_at,
        disabled: body.disabled,
        mobile_only: body.mobile_only,
        tags: tags.as_deref(),
    };
    match authed
        .ready
        .db
        .update_link_and_tags(id, &patch, &authed.change())
        .await
    {
        Ok(Some((link, created))) => {
            record(&authed, "link.updated", &link).await;
            record_new_tags(&authed, &created).await;
            let by = authed.id();
            tracing::info!(by, link_id = id, "link updated");
            Ok(Json(tagged_json(&app, &authed, role, &link).await?).into_response())
        }
        Ok(None) => Err(unwritten(&authed, id).await),
        Err(DbError::Conflict) => Err(ApiError::field("slug", SLUG_TAKEN)),
        Err(err) => Err(err.into()),
    }
}

/// `DELETE /api/v1/links/{id}`: a soft delete, by its creator, or an admin
/// or owner. The slug is free again until the link is restored.
pub(crate) async fn delete(authed: Actor, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (link, role) = find(&authed, id, false).await?;
    may_change(&authed, &link, role)?;
    if !authed.ready.db.delete_link(id, &authed.change()).await? {
        return Err(unwritten(&authed, id).await);
    }
    record(&authed, "link.deleted", &link).await;
    let by = authed.id();
    tracing::info!(by, link_id = id, "link deleted");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `POST /api/v1/links/{id}/restore`: by its creator, or an admin or
/// owner.
pub(crate) async fn restore(
    State(app): State<App>,
    authed: Actor,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    let (link, role) = find(&authed, id, true).await?;
    may_change(&authed, &link, role)?;
    match authed.ready.db.restore_link(id, &authed.change()).await {
        Ok(Some(link)) => {
            record(&authed, "link.restored", &link).await;
            let by = authed.id();
            tracing::info!(by, link_id = id, "link restored");
            Ok(Json(tagged_json(&app, &authed, role, &link).await?).into_response())
        }
        Ok(None) => Err(unwritten(&authed, id).await),
        Err(DbError::Conflict) => Err(ApiError::conflict(
            "Another link has taken its slug since. Change that one first.",
        )),
        Err(err) => Err(err.into()),
    }
}

/// `GET /api/v1/links/{id}/history`: every version of a link, live or
/// deleted, for every member.
pub(crate) async fn history(authed: Actor, Path(id): Path<i64>) -> Result<Response, ApiError> {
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
    authed: Actor,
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
    range_stats(&authed, &link, from, to)
        .await
        .map(|stats| Json(stats).into_response())
}

/// A link's counted clicks from day `from` to day `to`, both included:
/// what [`stats`] answers, and what the analytics page starts from.
pub(crate) async fn range_stats(
    authed: &Actor,
    link: &Link,
    from: i64,
    to: i64,
) -> Result<serde_json::Map<String, Value>, ApiError> {
    let id = link.id;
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
    let stats = [
        ("link_id", json!(id)),
        ("total", json!(link.clicks)),
        ("from", json!(hywarp_links::day_label(from))),
        ("to", json!(hywarp_links::day_label(to))),
        (
            "range_clicks",
            json!(counted.values().map(|c| c.clicks).sum::<i64>()),
        ),
        (
            "range_bots",
            json!(counted.values().map(|c| c.bots).sum::<i64>()),
        ),
        ("series", json!(series)),
        ("referrers", json!(referrers)),
    ];
    Ok(stats
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect())
}

/// `GET /api/v1/links/{id}/qr.svg`: the QR code of a live link's short URL
/// as an SVG image, for every member (viewers too), others `404`. Private to
/// the browser, and locked down so the image can run nothing if opened on
/// its own.
pub(crate) async fn qr(authed: Actor, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let (link, _) = find(&authed, id, false).await?;
    let url = format!("{}/{}", authed.ready.config.server.link_base(), link.slug);
    crate::qr::response(&url)
}

/// The slug a path names, and whether it asks for the preview page:
/// `/{slug}` or `/{slug}+`. Slugs cannot contain `+`, so the one trailing
/// `+` is the only way to ask, and reserved names are never slugs.
fn link_path(path: &str) -> Option<(&str, bool)> {
    let name = path.strip_prefix('/').unwrap_or_default();
    let (slug, preview) = name
        .strip_suffix('+')
        .map_or((name, false), |slug| (slug, true));
    hywarp_links::check_slug(slug)
        .is_ok()
        .then_some((slug, preview))
}

/// Every path outside the API: a short link's redirect or preview, or the
/// frontend. Only a `GET` or `HEAD` of a single path segment that could be
/// a slug reaches the database; reserved names and files never do. Such a
/// path with no live link is [`no_link`], on either host: every route of
/// the frontend starts with a reserved name, so none is ever taken for an
/// unknown slug (docs/adr/0014-short-link-domain.md).
pub(crate) async fn redirect_or_asset(State(app): State<App>, req: Request) -> Response {
    let named = matches!(*req.method(), Method::GET | Method::HEAD)
        .then(|| link_path(req.uri().path()))
        .flatten()
        .map(|(slug, preview)| (slug.to_string(), preview));
    // Only the dashboard host gets here without a slug: the short host
    // lets nothing else through, and is not matched before setup.
    let Some((slug, preview)) = named else {
        return crate::assets::serve(req).await;
    };
    let Ok(ready) = app.ready_state().await else {
        // Setup mode: no links yet.
        return crate::assets::serve(req).await;
    };
    match ready.db.link_target(&slug).await {
        Ok(Some(found)) => {
            let blocklist = match crate::abuse::blocklist(&app, &ready).await {
                Ok(blocklist) => blocklist,
                Err(err) => return err.into_response(),
            };
            let status = hywarp_links::link_status(
                found.taken_down_at,
                blocklist.blocks(&found.target_url),
                found.expires_at,
                found.disabled_at,
                app.now(),
            );
            // Taken-down, blocked, expired and disabled links count no click
            // and show no target, not even in a preview.
            if status != hywarp_links::LinkStatus::Active {
                return gone();
            }
            let mobile_only = found.mobile_only.0;
            let answer = if mobile_only && !from_mobile(req.headers()) {
                // Anything but a phone or tablet gets the QR code of the
                // short address, for the redirect and the preview alike:
                // no destination, no click
                // (docs/adr/0021-mobile-only-links.md).
                phone_page(&format!("{}/{slug}", ready.config.server.link_base()))
            } else if preview {
                // The preview shows where the link goes and counts nothing;
                // a taken-down or blocked link has none (answered above).
                preview_page(&found)
            } else {
                app.inner.metrics.lock().await.redirected();
                // A `HEAD` asks what a `GET` would answer; nobody was sent.
                // A `GET` is counted, and with detailed analytics on a
                // browser gets a brief page in place of the `302`
                // (ADR 0022).
                if req.method() == Method::GET {
                    crate::brief::count_and_answer(&app, ready, &found, &req).await
                } else {
                    redirect(&found.target_url)
                }
            };
            if mobile_only { varied(answer) } else { answer }
        }
        Ok(None) => no_link(),
        Err(err) => ApiError::from(err).into_response(),
    }
}

/// On the short host (`SHORT_URL`, ADR 0014) only `/healthz` and a single
/// path segment that could be a slug, with or without the preview `+`, get
/// through, `GET` or `HEAD`; the
/// dashboard, the API and every asset answer `404` there, so no cookie and
/// no application lives on that domain. Other hosts pass untouched.
pub(crate) async fn short_host(State(app): State<App>, req: Request, next: Next) -> Response {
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
    let slug = link_path(path).is_some();
    // The brief page of a short link reports its screen size to the host
    // it was served from (ADR 0022).
    let screen = req.method() == Method::POST && path == crate::brief::SCREEN_PATH;
    if !(screen || read && (health || slug)) {
        return ApiError::not_found().into_response();
    }
    next.run(req).await
}

/// The client hint Chromium browsers send with every request over HTTPS:
/// `?1` on a phone, `?0` elsewhere.
const SEC_CH_UA_MOBILE: header::HeaderName = header::HeaderName::from_static("sec-ch-ua-mobile");

/// Whether the request says it comes from a phone or tablet. A header that
/// is not text counts as not sent.
fn from_mobile(headers: &HeaderMap) -> bool {
    let text = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    hywarp_links::is_mobile(text(SEC_CH_UA_MOBILE), text(header::USER_AGENT))
}

/// Marks an answer of a mobile-only link as depending on the two headers
/// the device is read from, so a cache that keeps it despite `no-store`
/// never serves a phone's redirect to a desktop, or the QR page to a phone.
fn varied(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::VARY,
        HeaderValue::from_static("Sec-CH-UA-Mobile, User-Agent"),
    );
    response
}

/// Queues a click for the background worker, so the redirect never waits
/// for it. Only the referrer's host and whether the visitor looks like a
/// program are kept (docs/adr/0013-click-statistics.md), and with detailed
/// analytics on also `detail` (docs/adr/0022-detailed-analytics.md).
pub(crate) async fn count_click(
    app: &App,
    ready: Ready,
    link_id: i64,
    headers: &HeaderMap,
    detail: Option<Detail>,
) {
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
        detail,
    };
    app.inner.clicks.count(pending).await;
}

/// The styles of the preview and `410` pages, inline so their Content
/// Security Policy needs no other source: the stone and bronze palette of
/// the dashboard, light or dark as the visitor's system is set. The muted
/// text sits on white in light mode, where it keeps 4.5:1; the card keeps a
/// gutter on a phone, and the button is 44px tall to tap. A macro, so
/// `gone` can build its page with `concat!`.
macro_rules! page_style {
    () => {
        "\
        :root{color-scheme:light dark;--bg:oklch(0.97 0.001 106.424);--fg:oklch(0.147 0.004 49.25);\
        --muted:oklch(0.54 0.013 58.071);--card:oklch(1 0 0);\
        --border:oklch(0.923 0.003 48.717);--primary:oklch(0.5 0.1 58);\
        --on-primary:oklch(0.985 0.001 106.423)}\
        @media (prefers-color-scheme:dark){:root{--bg:oklch(0.147 0.004 49.25);\
        --fg:oklch(0.985 0.001 106.423);--muted:oklch(0.709 0.01 56.259);\
        --card:oklch(0.216 0.006 56.043);--border:oklch(1 0 0 / 10%);\
        --primary:oklch(0.76 0.11 68);--on-primary:oklch(0.216 0.006 56.043)}}\
        body{margin:0;padding:clamp(1rem,8vh,4rem) 1rem;background:var(--bg);color:var(--fg);\
        font-family:system-ui,sans-serif;line-height:1.5}\
        main{box-sizing:border-box;max-width:36rem;margin:0 auto;padding:clamp(1rem,5vw,1.5rem);\
        background:var(--card);border:1px solid var(--border);border-radius:.625rem}\
        h1{font-size:1.25rem;line-height:1.3;margin:.5rem 0;overflow-wrap:anywhere}\
        .note{color:var(--muted);font-size:.875rem;margin:.5rem 0}\
        .target{font-family:ui-monospace,monospace;overflow-wrap:anywhere;margin:.5rem 0 1rem}\
        .go{display:inline-flex;align-items:center;box-sizing:border-box;min-height:2.75rem;\
        padding:0 1.25rem;background:var(--primary);color:var(--on-primary);\
        border-radius:.5rem;text-decoration:none;font-weight:600}\
        .go:hover{text-decoration:underline}\
        .go:focus-visible{outline:2px solid var(--primary);outline-offset:2px}\
        .qr{display:block;box-sizing:border-box;width:100%;max-width:16rem;margin:1rem 0;\
        padding:.5rem;background:#fff;border:1px solid var(--border);border-radius:.5rem}\
        .qr svg{display:block;width:100%;height:auto}"
    };
}
pub(crate) use page_style;

/// `410 Gone` with a small page and no target: the one answer for a link
/// that has expired or been disabled (docs/adr/0015-link-expiry.md), or
/// that a site admin took down or whose host is blocked
/// (docs/adr/0016-abuse-controls.md). Never cached, so a change takes
/// effect at once.
fn gone() -> Response {
    const PAGE: &str = concat!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n\
         <meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"robots\" content=\"noindex\">\n<title>Link unavailable</title>\n<style>",
        page_style!(),
        "</style>\n</head>\n<body>\n<main>\n\
         <h1>This link is no longer available</h1>\n\
         <p class=\"note\">It has expired or been turned off. Ask the person who shared it for a working link.</p>\n</main>\n</body>\n</html>\n",
    );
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

/// `404 Not Found` with a small page: the answer for a path that could be
/// a slug but is no live link, so link checkers and crawlers see that it is
/// not there. It says nothing about why. It wears the preview page's
/// styles, light or dark as the visitor's system is set, runs no script
/// and is never cached, so a link created later answers at once.
fn no_link() -> Response {
    let page = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n\
         <meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"robots\" content=\"noindex\">\n<title>Link not found</title>\n\
         <style>{style}</style>\n</head>\n<body>\n<main>\n\
         <h1>There is no link here</h1>\n\
         <p class=\"note\">Check the address for a typo, or ask the person who shared it.</p>\n\
         </main>\n</body>\n</html>\n",
        style = page_style!(),
    );
    (
        StatusCode::NOT_FOUND,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(
                    "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; \
                     form-action 'none'; frame-ancestors 'none'",
                ),
            ),
        ],
        page,
    )
        .into_response()
}

/// `302` to `target`, never cached, so a changed target takes effect at
/// once.
pub(crate) fn redirect(target: &str) -> Response {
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

/// Text escaped for HTML text and double quoted attributes.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// What a mobile-only link answers anything but a phone or tablet
/// (docs/adr/0021-mobile-only-links.md): the QR code of the short address
/// `url`, the address as text, and a line saying to open it on a phone.
/// Never the destination or the link's title, and no way on from here. The
/// code is drawn in the page, black on white in light and dark alike so a
/// camera reads it; the page has no script, loads nothing, is never cached
/// and sends no referrer, and counts no click.
pub(crate) fn phone_page(url: &str) -> Response {
    let code = match crate::qr::inline(url) {
        Ok(code) => code,
        Err(err) => return err.into_response(),
    };
    let address = escape(url);
    let page = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n\
         <meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"robots\" content=\"noindex\">\n<title>Open this link on a phone or tablet</title>\n\
         <style>{style}</style>\n</head>\n<body>\n<main>\n\
         <h1>Open this link on a phone or tablet</h1>\n\
         <div class=\"qr\" role=\"img\" aria-label=\"QR code of {address}\">{code}</div>\n\
         <p class=\"note\">Scan the code with its camera, or type this address into its browser:</p>\n\
         <p class=\"target\">{address}</p>\n\
         </main>\n</body>\n</html>\n",
        style = page_style!(),
    );
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(
                    "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; \
                     form-action 'none'; frame-ancestors 'none'",
                ),
            ),
            (
                header::REFERRER_POLICY,
                HeaderValue::from_static("no-referrer"),
            ),
        ],
        page,
    )
        .into_response()
}

/// The preview page (`/{slug}+`, docs/adr/0014-short-link-domain.md): the
/// destination as text, the link's title and, in an organization, its
/// name, and a link to follow. It has no script, loads nothing, is never cached and sends no
/// referrer, and counts no click.
fn preview_page(found: &LinkTarget) -> Response {
    let target = escape(&found.target_url);
    let title = if found.title.is_empty() {
        String::new()
    } else {
        format!("<h1>{}</h1>\n", escape(&found.title))
    };
    let shared = found
        .organization_name
        .as_deref()
        .map_or_else(String::new, |name| {
            format!("<p class=\"note\">Shared in {}</p>\n", escape(name))
        });
    let page = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n\
         <meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"robots\" content=\"noindex\">\n<title>Where this short link goes</title>\n\
         <style>{style}</style>\n</head>\n<body>\n<main>\n\
         <p class=\"note\">This short link goes to</p>\n\
         {title}<p class=\"target\">{target}</p>\n\
         {shared}\
         <a class=\"go\" href=\"{target}\" rel=\"noreferrer noopener nofollow\">Continue to this address</a>\n\
         </main>\n</body>\n</html>\n",
        style = page_style!(),
    );
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(
                    "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; \
                     form-action 'none'; frame-ancestors 'none'",
                ),
            ),
            (
                header::REFERRER_POLICY,
                HeaderValue::from_static("no-referrer"),
            ),
        ],
        page,
    )
        .into_response()
}
