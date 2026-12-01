// SPDX-License-Identifier: AGPL-3.0-or-later

//! Organizations, their members, invitations, activity and logo
//! (docs/API.md, docs/adr/0011-organizations.md,
//! docs/adr/0012-organization-details.md,
//! docs/adr/0023-organization-switcher-and-settings.md).
//!
//! Every handler finds the caller's live membership of a live
//! organization first. A personal workspace, a deleted organization or
//! one the caller is not a member of answers `404`, as if it did not
//! exist; site admins are no exception. Only then is the caller's role
//! checked, and a role too low answers `403`. The one exception is the
//! site admins' repair of an organization without an Owner, which sees
//! its members and never its links.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use hywarp_config::Mail;
use hywarp_db::{
    Appointment, DbError, Invitation, LinkDefaults, Logo, Member, NewInvitation, NewOrganization,
    OrganizationPatch, Resend, SEND_FAILED, SEND_LINK, SEND_PENDING, SEND_SENT, User, Workspace,
    WorkspaceKind, WorkspaceRole,
};
use hywarp_links::logo::LogoType;
use hywarp_setup::FieldErrors;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::audit::Scope;
use crate::links::workspace_json;
use crate::links_csv::Upload;
use crate::users::Page;
use crate::{Admin, ApiError, App, Authed, Body, Ready};

/// How long an invitation works: a week, long enough to be seen after a
/// weekend away, short enough that a forgotten one stops working.
pub(crate) const INVITATION_SECONDS: i64 = 7 * 86_400;

/// Invitations one user may send per window, first sends and repeats
/// together, so an organization cannot be used to send email in bulk.
const INVITES_PER_USER: usize = 20;

/// Times one invitation may be sent again per window, so it cannot be
/// used to fill one inbox.
const RESENDS_PER_INVITATION: usize = 3;

/// Largest body of a logo upload: one byte over the largest logo, so a
/// file just over the cap is refused as too large by its own check.
pub(crate) const LOGO_BODY_MAX: usize = hywarp_links::logo::LOGO_MAX + 1;

const INVITATION_SUBJECT: &str = "You are invited to an organization";
const BAD_LOGO: &str = "Use a PNG, JPEG or WebP image of at most 256 KiB.";

const TAKEN: &str = "This address is taken. Choose another.";
const NO_ADDRESS: &str =
    "This name gives no usable address. Enter an address of 3 to 40 letters, digits or dashes.";
const LAST_OWNER: &str =
    "An organization needs at least one owner. Make someone else an owner first.";
const ROLES: &str = "Choose owner, admin, member or viewer.";

/// An organization's name and slug, checked.
pub(crate) struct Checked {
    pub(crate) name: String,
    pub(crate) slug: String,
    /// The field a taken slug is reported on: the slug's, or the name's
    /// when the slug was made from it.
    pub(crate) slug_field: &'static str,
}

impl Checked {
    pub(crate) fn organization(&self) -> NewOrganization<'_> {
        NewOrganization {
            name: &self.name,
            slug: &self.slug,
        }
    }
}

/// Checks a new organization's name and slug, reporting on `name_field`
/// and `slug_field`. Without a slug, or with an empty one, the slug is
/// made from the name.
pub(crate) fn check_new(
    name: &str,
    slug: Option<&str>,
    name_field: &'static str,
    slug_field: &'static str,
) -> Result<Checked, FieldErrors> {
    let mut errors = FieldErrors::new();
    let name = hywarp_setup::check_name(name)
        .map_err(|err| errors.insert(name_field, err))
        .ok();
    let sent = slug.map(str::trim).filter(|slug| !slug.is_empty());
    let (slug_field, slug) = match sent {
        Some(slug) => (
            slug_field,
            hywarp_links::check_organization_slug(slug)
                .map_err(|err| errors.insert(slug_field, err))
                .ok(),
        ),
        None => (
            name_field,
            name.as_deref().and_then(|name| {
                hywarp_links::check_organization_slug(&hywarp_links::organization_slug_from(name))
                    .map_err(|_| errors.insert(name_field, NO_ADDRESS.into()))
                    .ok()
            }),
        ),
    };
    match (name, slug) {
        (Some(name), Some(slug)) => Ok(Checked {
            name,
            slug,
            slug_field,
        }),
        _ => Err(errors),
    }
}

/// `422` for a slug a live workspace has.
pub(crate) fn taken(field: &'static str) -> ApiError {
    ApiError::field(field, TAKEN)
}

/// `422` unless `checked`'s slug is free. A slug taken between this check
/// and the write is refused by the database, and answered alike.
pub(crate) async fn slug_free(ready: &Ready, checked: &Checked) -> Result<(), ApiError> {
    if ready.db.organization_slug_taken(&checked.slug).await? {
        Err(taken(checked.slug_field))
    } else {
        Ok(())
    }
}

/// Records the organizations a new user is in: the one they made, and
/// the one their invitation was for.
pub(crate) async fn record_sign_up(
    ready: &Ready,
    now: i64,
    user: &User,
    invitation: Option<&Invitation>,
    ip: &str,
) -> Result<(), ApiError> {
    let joined = invitation.map(|invitation| invitation.workspace_id);
    for workspace in ready.db.workspaces(user.id).await? {
        if workspace.kind == WorkspaceKind::Personal {
            continue;
        }
        let (action, target, detail) = if joined == Some(workspace.id) {
            (
                "member.joined",
                format!("organization:{}:user:{}", workspace.id, user.id),
                user.email.as_str(),
            )
        } else {
            (
                "organization.created",
                format!("organization:{}", workspace.id),
                workspace.name.as_str(),
            )
        };
        let scope = Scope {
            workspace_id: workspace.id,
            detail: Some(detail),
        };
        crate::audit::write(
            ready,
            now,
            Some(user),
            action,
            Some(&target),
            ip,
            Some(scope),
        )
        .await;
    }
    Ok(())
}

/// After a sign-up's write found a value taken: `422` on the slug when
/// the email has no account, so the slug was taken since it was checked.
/// Saying so tells nothing about the email.
pub(crate) async fn blame_slug(
    ready: &Ready,
    email: &str,
    organization: Option<&Checked>,
) -> Result<(), ApiError> {
    let Some(organization) = organization else {
        return Ok(());
    };
    ready
        .db
        .credentials_by_email(email)
        .await
        .map_err(ApiError::from)
        .and_then(|found| {
            found
                .map(drop)
                .ok_or_else(|| taken(organization.slug_field))
        })
}

fn member_json(member: &Member) -> Value {
    json!({
        "user_id": member.user_id,
        "email": member.email,
        "name": member.name,
        "role": member.role.as_str(),
        "created_at": member.created_at,
        "updated_at": member.updated_at,
        "created_by": member.created_by,
        "updated_by": member.updated_by,
    })
}

/// An invitation as listed. `link` is its link, given only to the inviter
/// of an installation that sends no email, and only in the answer to the
/// write that made it.
fn invitation_json(invitation: &Invitation, link: Option<&str>) -> Value {
    json!({
        "id": invitation.id,
        "workspace_id": invitation.workspace_id,
        "email": invitation.email,
        "role": invitation.role.as_str(),
        "created_at": invitation.created_at,
        "created_by": invitation.created_by,
        "expires_at": invitation.expires_at,
        "sent_at": invitation.sent_at,
        "send_status": invitation.send_status,
        "link": link,
    })
}

fn items(items: Vec<Value>) -> Response {
    Json(json!({ "items": items })).into_response()
}

fn paged(items: Vec<Value>, total: i64, page: i64, per_page: i64) -> Response {
    Json(json!({
        "items": items,
        "total": total,
        "page": page,
        "per_page": per_page,
    }))
    .into_response()
}

/// Where a member's browser loads an organization's logo from. The start
/// of the hash makes a new logo a new address.
pub(crate) fn logo_path(id: i64, hash: &str) -> String {
    let version = hash.get(..16).unwrap_or(hash);
    format!("/api/v1/organizations/{id}/logo?v={version}")
}

/// The caller's live organization; `404` for anything else.
async fn organization(authed: &Authed, id: i64) -> Result<Workspace, ApiError> {
    authed
        .ready
        .db
        .workspace(id, authed.user.id)
        .await?
        .filter(|workspace| workspace.kind == WorkspaceKind::Organization)
        .ok_or_else(ApiError::not_found)
}

/// The caller's live organization when their role is at least `role`;
/// `404` for anything else, `403` for a role too low.
async fn organization_as(
    authed: &Authed,
    id: i64,
    role: WorkspaceRole,
    detail: &str,
) -> Result<Workspace, ApiError> {
    let workspace = organization(authed, id).await?;
    if workspace.role >= role {
        Ok(workspace)
    } else {
        Err(ApiError::forbidden(detail))
    }
}

/// Admins and owners only.
pub(crate) async fn managed(authed: &Authed, id: i64) -> Result<Workspace, ApiError> {
    organization_as(
        authed,
        id,
        WorkspaceRole::Admin,
        "Only admins and owners can do that.",
    )
    .await
}

/// Owners only.
async fn owned(authed: &Authed, id: i64) -> Result<Workspace, ApiError> {
    organization_as(authed, id, WorkspaceRole::Owner, "Only owners can do that.").await
}

/// Records what `authed` did in organization `id`, with a few words on
/// what it touched for the organization's own log.
pub(crate) async fn record(authed: &Authed, id: i64, action: &str, target: &str, detail: &str) {
    let scope = Scope {
        workspace_id: id,
        detail: Some(detail),
    };
    crate::audit::record_in(&crate::Actor::from(authed.clone()), scope, action, target).await;
}

fn parse_role(role: &str) -> Result<WorkspaceRole, ApiError> {
    WorkspaceRole::parse(role).ok_or_else(|| ApiError::field("role", ROLES))
}

#[derive(Deserialize)]
pub(crate) struct Create {
    name: String,
    slug: Option<String>,
}

/// `POST /api/v1/organizations`: a new organization, the caller its
/// Owner.
pub(crate) async fn create(authed: Authed, Body(body): Body<Create>) -> Result<Response, ApiError> {
    let checked =
        check_new(&body.name, body.slug.as_deref(), "name", "slug").map_err(ApiError::invalid)?;
    slug_free(&authed.ready, &checked).await?;
    let created = authed
        .ready
        .db
        .create_organization(&checked.organization(), authed.user.id, &authed.change())
        .await;
    let workspace = match created {
        Ok(workspace) => workspace,
        Err(DbError::Conflict) => return Err(taken(checked.slug_field)),
        Err(err) => return Err(err.into()),
    };
    record(
        &authed,
        workspace.id,
        "organization.created",
        &format!("organization:{}", workspace.id),
        &workspace.name,
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = workspace.id,
        "organization created"
    );
    Ok((StatusCode::CREATED, Json(workspace_json(&workspace))).into_response())
}

/// `GET /api/v1/organizations/{id}`: for every member.
pub(crate) async fn get_one(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let workspace = organization(&authed, id).await?;
    Ok(Json(workspace_json(&workspace)).into_response())
}

#[derive(Deserialize)]
pub(crate) struct Update {
    name: Option<String>,
    slug: Option<String>,
    description: Option<String>,
}

/// `PATCH /api/v1/organizations/{id}`: Owners rename it or change its
/// slug; admins and owners change its description. An empty slug leaves
/// it as it is.
pub(crate) async fn update(
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<Update>,
) -> Result<Response, ApiError> {
    let workspace = managed(&authed, id).await?;
    let sent_slug = body.slug.as_deref().filter(|slug| !slug.trim().is_empty());
    if (body.name.is_some() || sent_slug.is_some()) && workspace.role != WorkspaceRole::Owner {
        return Err(ApiError::forbidden(
            "Only owners can change the name or the address.",
        ));
    }
    let mut errors = FieldErrors::new();
    let name = body.name.as_deref().and_then(|name| {
        hywarp_setup::check_name(name)
            .map_err(|err| errors.insert("name", err))
            .ok()
    });
    let slug = sent_slug.and_then(|slug| {
        hywarp_links::check_organization_slug(slug)
            .map_err(|err| errors.insert("slug", err))
            .ok()
    });
    let description = body.description.as_deref().and_then(|description| {
        hywarp_links::check_description(description)
            .map_err(|err| errors.insert("description", err))
            .ok()
    });
    if !errors.is_empty() {
        return Err(ApiError::invalid(errors));
    }
    let patch = OrganizationPatch {
        name: name.as_deref(),
        slug: slug.as_deref(),
        description: description.as_deref(),
    };
    match authed
        .ready
        .db
        .update_organization(id, &patch, &authed.change())
        .await
    {
        Ok(true) => {}
        // Deleted in the meantime.
        Ok(false) => return Err(ApiError::not_found()),
        Err(DbError::Conflict) => return Err(taken("slug")),
        Err(err) => return Err(err.into()),
    }
    let changed = [
        ("name", name.is_some()),
        ("address", slug.is_some()),
        ("description", description.is_some()),
    ];
    let changed: Vec<&str> = changed
        .into_iter()
        .filter_map(|(field, sent)| sent.then_some(field))
        .collect();
    record(
        &authed,
        id,
        "organization.updated",
        &format!("organization:{id}"),
        &changed.join(", "),
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        "organization updated"
    );
    get_one(authed, Path(id)).await
}

#[derive(Deserialize)]
pub(crate) struct LinkDefaultsBody {
    expiry_days: Option<i64>,
    mobile_only: bool,
    members_custom_slugs: bool,
}

/// `PUT /api/v1/organizations/{id}/link-defaults`: admins and owners set
/// what new links in the organization get when their request leaves a
/// field out (docs/adr/0025-link-defaults.md).
pub(crate) async fn set_link_defaults(
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<LinkDefaultsBody>,
) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    if body
        .expiry_days
        .is_some_and(|days| !(1..=crate::links::EXPIRY_DAYS_MAX).contains(&days))
    {
        return Err(ApiError::field(
            "expiry_days",
            format!(
                "Use a number of days between 1 and {}, or none.",
                crate::links::EXPIRY_DAYS_MAX
            ),
        ));
    }
    let defaults = LinkDefaults {
        expiry_days: body.expiry_days,
        mobile_only: body.mobile_only,
        members_custom_slugs: body.members_custom_slugs,
    };
    // A personal workspace or one deleted in the meantime changes nothing,
    // and its event is not recorded.
    authed
        .ready
        .db
        .set_link_defaults(id, &defaults, &authed.change())
        .await?
        .then_some(())
        .ok_or_else(ApiError::not_found)?;
    record(
        &authed,
        id,
        "organization.link_defaults_changed",
        &format!("organization:{id}"),
        &defaults_detail(&defaults),
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        "link defaults changed"
    );
    get_one(authed, Path(id)).await
}

/// The link defaults in a few words, for the organization's activity.
fn defaults_detail(defaults: &LinkDefaults) -> String {
    let expiry = defaults
        .expiry_days
        .map_or("no expiry".to_string(), |days| {
            format!("expire after {days} days")
        });
    let mobile = if defaults.mobile_only {
        "mobile only"
    } else {
        "every device"
    };
    let slugs = if defaults.members_custom_slugs {
        "members choose slugs"
    } else {
        "generated slugs for members"
    };
    format!("{expiry}, {mobile}, {slugs}")
}

/// `PUT /api/v1/organizations/{id}/logo`: admins and owners set the logo
/// from the bytes of a PNG, JPEG or WebP image. What the upload calls
/// itself is never read: the bytes decide, and anything else is refused.
pub(crate) async fn set_logo(
    authed: Authed,
    Path(id): Path<i64>,
    Upload(body): Upload,
) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    let kind =
        hywarp_links::logo::logo_type(&body).ok_or_else(|| ApiError::field("logo", BAD_LOGO))?;
    let logo = Logo {
        hash: hywarp_auth::digest_hex(&body),
        content_type: kind.content_type().into(),
        bytes: body.into(),
    };
    if !authed
        .ready
        .db
        .set_logo(id, Some(&logo), &authed.change())
        .await?
    {
        return Err(ApiError::not_found());
    }
    record(
        &authed,
        id,
        "organization.logo_set",
        &format!("organization:{id}"),
        kind.content_type(),
    )
    .await;
    tracing::info!(by = authed.user.id, workspace_id = id, "logo set");
    get_one(authed, Path(id)).await
}

/// `DELETE /api/v1/organizations/{id}/logo`: admins and owners take the
/// logo away.
pub(crate) async fn remove_logo(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let workspace = managed(&authed, id).await?;
    if workspace.logo_hash.is_none()
        || !authed.ready.db.set_logo(id, None, &authed.change()).await?
    {
        return Err(ApiError::not_found());
    }
    record(
        &authed,
        id,
        "organization.logo_removed",
        &format!("organization:{id}"),
        "",
    )
    .await;
    tracing::info!(by = authed.user.id, workspace_id = id, "logo removed");
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `GET /api/v1/organizations/{id}/logo`: the logo, for members only. It
/// goes out as the image type found when it was uploaded, never as
/// anything a browser could run: the type is one of three constants,
/// sniffing is off on every answer, and the policy lets the answer load
/// nothing if it is opened on its own.
pub(crate) async fn logo(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    organization(&authed, id).await?;
    let logo = authed
        .ready
        .db
        .logo(id)
        .await
        .map_err(ApiError::from)
        .and_then(|logo| logo.ok_or_else(ApiError::not_found))?;
    let kind = LogoType::from_content_type(&logo.content_type).ok_or_else(ApiError::not_found)?;
    Ok((
        [
            (header::CONTENT_TYPE, kind.content_type()),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox",
            ),
            (
                header::HeaderName::from_static("cross-origin-resource-policy"),
                "same-origin",
            ),
        ],
        logo.bytes,
    )
        .into_response())
}

/// `DELETE /api/v1/organizations/{id}`: a soft delete, by an Owner.
pub(crate) async fn delete(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    owned(&authed, id).await?;
    if !authed
        .ready
        .db
        .delete_organization(id, &authed.change())
        .await?
    {
        return Err(ApiError::not_found());
    }
    record(
        &authed,
        id,
        "organization.deleted",
        &format!("organization:{id}"),
        "",
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        "organization deleted"
    );
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `GET /api/v1/organizations/deleted`: the deleted organizations the
/// caller is an Owner of.
pub(crate) async fn deleted(authed: Authed) -> Result<Response, ApiError> {
    let deleted = authed
        .ready
        .db
        .deleted_organizations(authed.user.id)
        .await?;
    Ok(items(
        deleted
            .iter()
            .map(|d| {
                json!({
                    "id": d.workspace.id,
                    "kind": d.workspace.kind.as_str(),
                    "name": d.workspace.name,
                    "slug": d.workspace.slug,
                    "role": d.workspace.role.as_str(),
                    "created_at": d.workspace.created_at,
                    "description": d.workspace.description,
                    "logo": Value::Null,
                    "deleted_at": d.deleted_at,
                    "deleted_by": d.deleted_by,
                })
            })
            .collect(),
    ))
}

/// `POST /api/v1/organizations/{id}/restore`: by an Owner of the deleted
/// organization.
pub(crate) async fn restore(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    let owner = authed
        .ready
        .db
        .deleted_organizations(authed.user.id)
        .await?
        .iter()
        .any(|d| d.workspace.id == id);
    if !owner {
        return Err(ApiError::not_found());
    }
    match authed
        .ready
        .db
        .restore_organization(id, &authed.change())
        .await
    {
        Ok(true) => {}
        // Restored in the meantime.
        Ok(false) => return Err(ApiError::not_found()),
        Err(DbError::Conflict) => {
            return Err(ApiError::conflict(
                "Another organization has taken its slug since. Change that one first.",
            ));
        }
        Err(err) => return Err(err.into()),
    }
    record(
        &authed,
        id,
        "organization.restored",
        &format!("organization:{id}"),
        "",
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        "organization restored"
    );
    get_one(authed, Path(id)).await
}

/// `GET /api/v1/organizations/{id}/history`: for admins and owners.
pub(crate) async fn history(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    let versions = authed.ready.db.workspace_history(id).await?;
    Ok(items(
        versions
            .iter()
            .map(|v| {
                json!({
                    "version": v.version,
                    "change": v.change_type,
                    "changed_at": v.changed_at,
                    "changed_by": v.changed_by,
                    "name": v.name,
                    "slug": v.slug,
                    "description": v.description,
                    "logo_hash": v.logo_hash,
                    "link_defaults": {
                        "expiry_days": v.default_expiry_days,
                        "mobile_only": v.default_mobile_only.0,
                        "members_custom_slugs": v.members_custom_slugs.0,
                    },
                })
            })
            .collect(),
    ))
}

#[derive(Deserialize)]
pub(crate) struct MemberQuery {
    page: Option<i64>,
    per_page: Option<i64>,
    q: Option<String>,
}

/// `GET /api/v1/organizations/{id}/members?q=&page=&per_page=`: a page of
/// the members whose name or email matches `q`, for every member.
pub(crate) async fn members(
    authed: Authed,
    Path(id): Path<i64>,
    Query(query): Query<MemberQuery>,
) -> Result<Response, ApiError> {
    organization(&authed, id).await?;
    let page = Page {
        page: query.page,
        per_page: query.per_page,
    };
    let (per_page, number) = page.resolve();
    let (members, total) = authed
        .ready
        .db
        .members_page(id, query.q.as_deref(), per_page, (number - 1) * per_page)
        .await?;
    Ok(paged(
        members.iter().map(member_json).collect(),
        total,
        number,
        per_page,
    ))
}

/// `GET /api/v1/organizations/{id}/activity?page=&per_page=`: what
/// happened in this organization, newest first, for admins and owners.
/// Only events recorded for this organization are read, and never the
/// address they came from.
pub(crate) async fn activity(
    authed: Authed,
    Path(id): Path<i64>,
    Query(page): Query<Page>,
) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    let (per_page, number) = page.resolve();
    let (events, total) = authed
        .ready
        .db
        .list_activity(id, per_page, (number - 1) * per_page)
        .await?;
    let items = events
        .iter()
        .map(|event| {
            json!({
                "id": event.id,
                "created_at": event.created_at,
                "created_by": event.created_by,
                "created_by_email": event.created_by_email,
                "token_name": event.token_name,
                "action": event.action,
                "target": event.target,
                "detail": event.detail,
            })
        })
        .collect();
    Ok(paged(items, total, number, per_page))
}

/// `GET /api/v1/organizations/{id}/members/history`: for admins and
/// owners.
pub(crate) async fn member_history(
    authed: Authed,
    Path(id): Path<i64>,
) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    let versions = authed.ready.db.member_history(id).await?;
    Ok(items(
        versions
            .iter()
            .map(|v| {
                json!({
                    "version": v.version,
                    "change": v.change_type,
                    "changed_at": v.changed_at,
                    "changed_by": v.changed_by,
                    "user_id": v.user_id,
                    "role": v.role,
                })
            })
            .collect(),
    ))
}

/// A live member of the organization; `404` otherwise.
async fn member_of(authed: &Authed, id: i64, user_id: i64) -> Result<Member, ApiError> {
    authed
        .ready
        .db
        .member(id, user_id)
        .await?
        .ok_or_else(ApiError::not_found)
}

#[derive(Deserialize)]
pub(crate) struct SetRole {
    role: String,
}

/// `PATCH /api/v1/organizations/{id}/members/{user_id}`: admins and
/// owners change roles; only Owners grant Owner or change an Owner, and
/// the last Owner stays one.
pub(crate) async fn set_role(
    authed: Authed,
    Path((id, user_id)): Path<(i64, i64)>,
    Body(body): Body<SetRole>,
) -> Result<Response, ApiError> {
    let workspace = managed(&authed, id).await?;
    let role = parse_role(&body.role)?;
    let member = member_of(&authed, id, user_id).await?;
    let owners_only = member.role == WorkspaceRole::Owner || role == WorkspaceRole::Owner;
    if owners_only && workspace.role != WorkspaceRole::Owner {
        return Err(ApiError::forbidden(
            "Only owners can make someone an owner or change an owner.",
        ));
    }
    if !authed
        .ready
        .db
        .set_member_role(id, user_id, role, &authed.change())
        .await?
    {
        return Err(ApiError::conflict(LAST_OWNER));
    }
    record(
        &authed,
        id,
        "member.role_changed",
        &format!("organization:{id}:user:{user_id}"),
        &format!("{} to {}", member.email, role.as_str()),
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        user_id,
        "member role changed"
    );
    let member = Member {
        role,
        updated_at: authed.now,
        updated_by: Some(authed.user.id),
        ..member
    };
    Ok(Json(member_json(&member)).into_response())
}

/// `DELETE /api/v1/organizations/{id}/members/{user_id}`: admins and
/// owners remove others (only Owners remove an Owner); every member
/// removes themselves, which is leaving. The last Owner stays.
pub(crate) async fn remove(
    authed: Authed,
    Path((id, user_id)): Path<(i64, i64)>,
) -> Result<Response, ApiError> {
    let leaving = user_id == authed.user.id;
    let workspace = if leaving {
        organization(&authed, id).await?
    } else {
        managed(&authed, id).await?
    };
    let member = member_of(&authed, id, user_id).await?;
    if member.role == WorkspaceRole::Owner && workspace.role != WorkspaceRole::Owner {
        return Err(ApiError::forbidden("Only owners can remove an owner."));
    }
    if !authed
        .ready
        .db
        .remove_member(id, user_id, &authed.change())
        .await?
    {
        return Err(ApiError::conflict(LAST_OWNER));
    }
    let action = if leaving {
        "member.left"
    } else {
        "member.removed"
    };
    record(
        &authed,
        id,
        action,
        &format!("organization:{id}:user:{user_id}"),
        &member.email,
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        user_id,
        action,
        "membership ended"
    );
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
pub(crate) struct Transfer {
    user_id: i64,
}

/// `POST /api/v1/organizations/{id}/transfer`: an Owner hands the
/// organization to another member, who becomes Owner while the caller
/// becomes Admin, in one write.
pub(crate) async fn transfer(
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<Transfer>,
) -> Result<Response, ApiError> {
    owned(&authed, id).await?;
    let user_id = body.user_id;
    if user_id == authed.user.id {
        return Err(ApiError::field(
            "user_id",
            "You are an owner already. Choose another member.",
        ));
    }
    let member = member_of(&authed, id, user_id).await?;
    if !authed
        .ready
        .db
        .transfer_ownership(id, authed.user.id, user_id, &authed.change())
        .await?
    {
        return Err(ApiError::conflict(
            "That member left in the meantime. Choose another member.",
        ));
    }
    record(
        &authed,
        id,
        "organization.transferred",
        &format!("organization:{id}:user:{user_id}"),
        &member.email,
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        user_id,
        "ownership transferred"
    );
    get_one(authed, Path(id)).await
}

/// `GET /api/v1/admin/organizations/ownerless`: for site admins, the live
/// organizations without a live Owner and their members, never their
/// links (ADR 0012).
pub(crate) async fn ownerless(Admin(authed): Admin) -> Result<Response, ApiError> {
    let mut found = Vec::new();
    for organization in authed.ready.db.ownerless_organizations().await? {
        let members = authed.ready.db.members(organization.id).await?;
        found.push(json!({
            "id": organization.id,
            "name": organization.name,
            "slug": organization.slug,
            "created_at": organization.created_at,
            "members": members.iter().map(member_json).collect::<Vec<_>>(),
        }));
    }
    Ok(items(found))
}

#[derive(Deserialize)]
pub(crate) struct Appoint {
    user_id: i64,
}

/// `POST /api/v1/admin/organizations/{id}/owner`: a site admin makes a
/// live member Owner of an organization that has no live Owner, such as
/// one whose last Owner's account was deleted with only Viewers left.
pub(crate) async fn appoint(
    Admin(authed): Admin,
    Path(id): Path<i64>,
    Body(body): Body<Appoint>,
) -> Result<Response, ApiError> {
    let user_id = body.user_id;
    match authed
        .ready
        .db
        .appoint_owner(id, user_id, &authed.change())
        .await?
    {
        Appointment::Done => {}
        Appointment::HasOwner => {
            return Err(ApiError::conflict(
                "This organization has an owner, who manages its members.",
            ));
        }
        Appointment::NotFound => return Err(ApiError::not_found()),
    }
    record(
        &authed,
        id,
        "member.owner_appointed",
        &format!("organization:{id}:user:{user_id}"),
        "",
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        user_id,
        "owner appointed"
    );
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// `GET /api/v1/organizations/{id}/invitations?page=&per_page=`: a page
/// of the invitations not accepted or revoked, for admins and owners.
pub(crate) async fn invitations(
    authed: Authed,
    Path(id): Path<i64>,
    Query(page): Query<Page>,
) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    let (per_page, number) = page.resolve();
    let (invitations, total) = authed
        .ready
        .db
        .invitations_page(id, per_page, (number - 1) * per_page)
        .await?;
    Ok(paged(
        invitations
            .iter()
            .map(|invitation| invitation_json(invitation, None))
            .collect(),
        total,
        number,
        per_page,
    ))
}

/// A new invitation token, the hash that is stored, and how its link
/// travels: by email when the installation sends email, else through the
/// inviter.
struct Outgoing {
    token: String,
    hash: String,
    mail: Option<Mail>,
}

impl Outgoing {
    fn new(app: &App, authed: &Authed) -> Result<Outgoing, ApiError> {
        let token = hywarp_auth::encode_token(&app.random::<32>()?);
        Ok(Outgoing {
            hash: hywarp_auth::token_hash(&token),
            token,
            mail: authed.ready.config.mail.clone(),
        })
    }

    fn send_status(&self) -> &'static str {
        if self.mail.is_some() {
            SEND_PENDING
        } else {
            SEND_LINK
        }
    }

    /// Sends the link by email in the background, or hands it to the
    /// inviter: the invitation as its write answers it.
    fn send(self, authed: &Authed, organization: &str, invitation: &Invitation) -> Value {
        let public_url = authed.ready.config.server.public_url.as_str();
        let link = format!("{public_url}/invite?token={}", self.token);
        let Some(mail) = self.mail else {
            return invitation_json(invitation, Some(&link));
        };
        let text = format!(
            "{inviter} ({inviter_email}) invited you to join {organization} on {app_name} as {role}.\n\n\
             Accept within a week here:\n\n\
             {link}\n\n\
             If you do not want to join, ignore this email.\n",
            inviter = authed.user.name,
            inviter_email = authed.user.email,
            app_name = crate::APP_NAME,
            role = invitation.role.as_str(),
        );
        let (ready, id, hash) = (authed.ready.clone(), invitation.id, self.hash);
        let to = invitation.email.clone();
        tokio::spawn(async move {
            let sent = crate::email::send(&mail, &to, INVITATION_SUBJECT, text).await;
            let status = match sent {
                Ok(()) => SEND_SENT,
                Err(err) => {
                    tracing::warn!(%err, invitation_id = id, "invitation not sent");
                    SEND_FAILED
                }
            };
            if let Err(err) = ready.db.set_invitation_send_status(id, &hash, status).await {
                tracing::warn!(%err, invitation_id = id, "invitation send status not kept");
            }
        });
        invitation_json(invitation, None)
    }
}

/// `409` when the account with this email is a member already.
async fn not_a_member(authed: &Authed, id: i64, email: &str) -> Result<(), ApiError> {
    let existing = authed.ready.db.credentials_by_email(email).await?;
    if let Some(credentials) = existing
        && authed
            .ready
            .db
            .member(id, credentials.user.id)
            .await?
            .is_some()
    {
        return Err(ApiError::conflict("That email is already a member."));
    }
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct Invite {
    email: String,
    role: String,
}

/// `POST /api/v1/organizations/{id}/invitations`: admins and owners
/// invite an email to a role no higher than their own. The link goes by
/// email; an installation that sends none answers with the link, for the
/// inviter to pass on.
pub(crate) async fn invite(
    State(app): State<App>,
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<Invite>,
) -> Result<Response, ApiError> {
    let workspace = managed(&authed, id).await?;
    let mut errors = FieldErrors::new();
    let email = hywarp_setup::check_email(&body.email)
        .map_err(|err| errors.insert("email", err))
        .ok();
    let role = WorkspaceRole::parse(&body.role).or_else(|| {
        errors.insert("role", ROLES.into());
        None
    });
    let (Some(email), Some(role)) = (email, role) else {
        return Err(ApiError::invalid(errors));
    };
    if role > workspace.role {
        return Err(ApiError::forbidden(
            "You can invite to your own role or a lower one.",
        ));
    }
    let key = format!("invite-user:{}", authed.user.id);
    {
        let mut limiter = app.inner.limiter.lock().await;
        limiter
            .check(&key, INVITES_PER_USER, authed.now)
            .map_err(ApiError::too_many)?;
        limiter.fail(&key, authed.now);
    }
    not_a_member(&authed, id, &email).await?;
    if authed.ready.db.invited(id, &email, authed.now, 0).await? {
        return Err(ApiError::conflict(
            "That email is already invited. Send that invitation again, or revoke it first.",
        ));
    }
    let outgoing = Outgoing::new(&app, &authed)?;
    let invitation = authed
        .ready
        .db
        .create_invitation(&NewInvitation {
            workspace_id: id,
            email: &email,
            role,
            token_hash: &outgoing.hash,
            expires_at: authed.now + INVITATION_SECONDS,
            send_status: outgoing.send_status(),
            change: authed.change(),
        })
        .await?;
    record(
        &authed,
        id,
        "invitation.created",
        &format!("invitation:{}", invitation.id),
        &format!("{email} as {}", role.as_str()),
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        invitation_id = invitation.id,
        "invitation sent"
    );
    let answer = outgoing.send(&authed, &workspace.name, &invitation);
    Ok((StatusCode::CREATED, Json(answer)).into_response())
}

/// An invitation of organization `id` that is not accepted or revoked,
/// when the caller's role reaches the role it grants; `404` when there is
/// none, `403` with `detail` for a role too low.
async fn open_invitation(
    authed: &Authed,
    workspace: &Workspace,
    invitation_id: i64,
    detail: &str,
) -> Result<Invitation, ApiError> {
    let invitation = authed
        .ready
        .db
        .invitation(invitation_id)
        .await?
        .filter(|invitation| {
            invitation.workspace_id == workspace.id && invitation.accepted_at.is_none()
        })
        .ok_or_else(ApiError::not_found)?;
    if invitation.role > workspace.role {
        return Err(ApiError::forbidden(detail));
    }
    Ok(invitation)
}

/// `409` for an invitation whose email was `invited` again since.
fn newest(invited: bool) -> Result<(), ApiError> {
    if invited {
        Err(ApiError::conflict(
            "That email has a newer invitation. Revoke this one.",
        ))
    } else {
        Ok(())
    }
}

/// `POST /api/v1/organizations/{id}/invitations/{invitation_id}/resend`:
/// admins and owners send an invitation again, an expired one too. It
/// gets a new token and a new week, so the link sent before stops
/// working: only the hash of a token is kept, so the old link could not
/// be sent a second time anyway.
pub(crate) async fn resend(
    State(app): State<App>,
    authed: Authed,
    Path((id, invitation_id)): Path<(i64, i64)>,
) -> Result<Response, ApiError> {
    let workspace = managed(&authed, id).await?;
    let invitation = open_invitation(
        &authed,
        &workspace,
        invitation_id,
        "Only owners can send an invitation to owner again.",
    )
    .await?;
    let (one, user) = (
        format!("invite-resend:{invitation_id}"),
        format!("invite-user:{}", authed.user.id),
    );
    {
        let mut limiter = app.inner.limiter.lock().await;
        limiter
            .check(&one, RESENDS_PER_INVITATION, authed.now)
            .and_then(|()| limiter.check(&user, INVITES_PER_USER, authed.now))
            .map_err(ApiError::too_many)?;
        limiter.fail(&one, authed.now);
        limiter.fail(&user, authed.now);
    }
    not_a_member(&authed, id, &invitation.email).await?;
    // An expired invitation may have been replaced by a newer one.
    authed
        .ready
        .db
        .invited(id, &invitation.email, authed.now, invitation_id)
        .await
        .map_err(ApiError::from)
        .and_then(newest)?;
    let outgoing = Outgoing::new(&app, &authed)?;
    let expires_at = authed.now + INVITATION_SECONDS;
    let send_status = outgoing.send_status();
    let resend = Resend {
        token_hash: &outgoing.hash,
        expires_at,
        send_status,
    };
    if !authed
        .ready
        .db
        .resend_invitation(invitation_id, &resend, &authed.change())
        .await?
    {
        // Accepted or revoked in the meantime.
        return Err(ApiError::not_found());
    }
    let invitation = Invitation {
        expires_at,
        sent_at: Some(authed.now),
        send_status: Some(send_status.into()),
        ..invitation
    };
    record(
        &authed,
        id,
        "invitation.resent",
        &format!("invitation:{invitation_id}"),
        &invitation.email,
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        invitation_id,
        "invitation sent again"
    );
    Ok(Json(outgoing.send(&authed, &workspace.name, &invitation)).into_response())
}

/// `DELETE /api/v1/organizations/{id}/invitations/{invitation_id}`:
/// admins and owners revoke an invitation not accepted yet; one to Owner
/// only Owners.
pub(crate) async fn revoke(
    authed: Authed,
    Path((id, invitation_id)): Path<(i64, i64)>,
) -> Result<Response, ApiError> {
    let workspace = managed(&authed, id).await?;
    let invitation = open_invitation(
        &authed,
        &workspace,
        invitation_id,
        "Only owners can revoke an invitation to owner.",
    )
    .await?;
    if !authed
        .ready
        .db
        .revoke_invitation(invitation_id, &authed.change())
        .await?
    {
        return Err(ApiError::not_found());
    }
    record(
        &authed,
        id,
        "invitation.revoked",
        &format!("invitation:{invitation_id}"),
        &invitation.email,
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        invitation_id,
        "invitation revoked"
    );
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// The invitation a token is for, while it can be accepted; `400`
/// otherwise.
pub(crate) async fn pending(ready: &Ready, token: &str, now: i64) -> Result<Invitation, ApiError> {
    ready
        .db
        .invitation_by_token(&hywarp_auth::token_hash(token))
        .await?
        .filter(|invitation| invitation.is_pending(now))
        .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, crate::email::BAD_LINK))
}

#[derive(Deserialize)]
pub(crate) struct Token {
    token: String,
}

/// `POST /api/v1/invitations/lookup`: what an invitation is for, without
/// signing in, so its page can offer sign-in or sign-up.
pub(crate) async fn lookup(
    State(app): State<App>,
    Body(body): Body<Token>,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let invitation = pending(&ready, &body.token, app.now()).await?;
    let registered = ready
        .db
        .credentials_by_email(&invitation.email)
        .await?
        .is_some();
    Ok(Json(json!({
        "organization": {
            "name": invitation.workspace_name,
            "slug": invitation.workspace_slug,
        },
        "email": invitation.email,
        "role": invitation.role.as_str(),
        "expires_at": invitation.expires_at,
        "registered": registered,
    }))
    .into_response())
}

/// `POST /api/v1/invitations/accept`: the signed-in user joins, when the
/// invitation was sent to their confirmed email.
pub(crate) async fn accept(authed: Authed, Body(body): Body<Token>) -> Result<Response, ApiError> {
    let invitation = pending(&authed.ready, &body.token, authed.now).await?;
    if invitation.email != authed.user.email || authed.user.email_verified_at.is_none() {
        return Err(ApiError::forbidden(
            "This invitation was sent to another email. Sign in with that one to accept it.",
        ));
    }
    let id = invitation.workspace_id;
    let already = ApiError::conflict("You are already a member of this organization.");
    if authed.ready.db.member(id, authed.user.id).await?.is_some() {
        return Err(already);
    }
    match authed
        .ready
        .db
        .accept_invitation(&invitation, authed.user.id, &authed.change())
        .await
    {
        Ok(true) => {}
        // Used, revoked or expired in the meantime.
        Ok(false) => {
            return Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                crate::email::BAD_LINK,
            ));
        }
        Err(DbError::Conflict) => return Err(already),
        Err(err) => return Err(err.into()),
    }
    record(
        &authed,
        id,
        "member.joined",
        &format!("organization:{id}:user:{}", authed.user.id),
        &authed.user.email,
    )
    .await;
    tracing::info!(
        user_id = authed.user.id,
        workspace_id = id,
        "invitation accepted"
    );
    get_one(authed, Path(id)).await
}
