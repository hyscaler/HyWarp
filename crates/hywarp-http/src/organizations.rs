// SPDX-License-Identifier: AGPL-3.0-or-later

//! Organizations, their members and invitations (docs/API.md,
//! docs/adr/0011-organizations.md, docs/adr/0012-organization-details.md).
//!
//! Every handler finds the caller's live membership of a live
//! organization first. A personal workspace, a deleted organization or
//! one the caller is not a member of answers `404`, as if it did not
//! exist; site admins are no exception. Only then is the caller's role
//! checked, and a role too low answers `403`. The one exception is the
//! site admins' repair of an organization without an Owner, which sees
//! its members and never its links.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use hywarp_db::{
    Appointment, DbError, Invitation, Member, NewInvitation, NewOrganization, OrganizationPatch,
    User, Workspace, WorkspaceKind, WorkspaceRole,
};
use hywarp_setup::FieldErrors;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::links::workspace_json;
use crate::{Admin, ApiError, App, Authed, Body, Ready};

/// How long an invitation works: a week, long enough to be seen after a
/// weekend away, short enough that a forgotten one stops working.
pub(crate) const INVITATION_SECONDS: i64 = 7 * 86_400;

/// Invitations one user may send per window, so an organization cannot
/// be used to send email in bulk.
const INVITES_PER_USER: usize = 20;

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
        let (action, target) = if joined == Some(workspace.id) {
            (
                "member.joined",
                format!("organization:{}:user:{}", workspace.id, user.id),
            )
        } else {
            (
                "organization.created",
                format!("organization:{}", workspace.id),
            )
        };
        crate::audit::record(ready, now, Some(user), action, Some(&target), ip).await;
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

fn invitation_json(invitation: &Invitation) -> Value {
    json!({
        "id": invitation.id,
        "workspace_id": invitation.workspace_id,
        "email": invitation.email,
        "role": invitation.role.as_str(),
        "created_at": invitation.created_at,
        "created_by": invitation.created_by,
        "expires_at": invitation.expires_at,
    })
}

fn items(items: Vec<Value>) -> Response {
    Json(json!({ "items": items })).into_response()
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
async fn managed(authed: &Authed, id: i64) -> Result<Workspace, ApiError> {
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
        "organization.created",
        &format!("organization:{}", workspace.id),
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
}

/// `PATCH /api/v1/organizations/{id}`: Owners rename it or change its
/// slug. An empty slug leaves it as it is.
pub(crate) async fn update(
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<Update>,
) -> Result<Response, ApiError> {
    owned(&authed, id).await?;
    let mut errors = FieldErrors::new();
    let name = body.name.as_deref().and_then(|name| {
        hywarp_setup::check_name(name)
            .map_err(|err| errors.insert("name", err))
            .ok()
    });
    let slug = body
        .slug
        .as_deref()
        .filter(|slug| !slug.trim().is_empty())
        .and_then(|slug| {
            hywarp_links::check_organization_slug(slug)
                .map_err(|err| errors.insert("slug", err))
                .ok()
        });
    if !errors.is_empty() {
        return Err(ApiError::invalid(errors));
    }
    let patch = OrganizationPatch {
        name: name.as_deref(),
        slug: slug.as_deref(),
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
    record(
        &authed,
        "organization.updated",
        &format!("organization:{id}"),
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        "organization updated"
    );
    get_one(authed, Path(id)).await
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
        "organization.deleted",
        &format!("organization:{id}"),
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
        "organization.restored",
        &format!("organization:{id}"),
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
                })
            })
            .collect(),
    ))
}

/// `GET /api/v1/organizations/{id}/members`: for every member.
pub(crate) async fn members(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    organization(&authed, id).await?;
    let members = authed.ready.db.members(id).await?;
    Ok(items(members.iter().map(member_json).collect()))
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
        "member.role_changed",
        &format!("organization:{id}:user:{user_id}"),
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
        action,
        &format!("organization:{id}:user:{user_id}"),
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
        "member.owner_appointed",
        &format!("organization:{id}:user:{user_id}"),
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

/// `GET /api/v1/organizations/{id}/invitations`: for admins and owners.
pub(crate) async fn invitations(authed: Authed, Path(id): Path<i64>) -> Result<Response, ApiError> {
    managed(&authed, id).await?;
    let invitations = authed.ready.db.invitations(id).await?;
    Ok(items(invitations.iter().map(invitation_json).collect()))
}

#[derive(Deserialize)]
pub(crate) struct Invite {
    email: String,
    role: String,
}

/// `POST /api/v1/organizations/{id}/invitations`: admins and owners
/// invite an email to a role no higher than their own. The link goes by
/// email only, so this needs SMTP.
pub(crate) async fn invite(
    State(app): State<App>,
    authed: Authed,
    Path(id): Path<i64>,
    Body(body): Body<Invite>,
) -> Result<Response, ApiError> {
    let workspace = managed(&authed, id).await?;
    let mail = authed.ready.config.mail.clone().ok_or_else(|| {
        ApiError::conflict(
            "Invitations go by email, and this server sends none. Ask its admin to set up SMTP.",
        )
    })?;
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
    let existing = authed.ready.db.credentials_by_email(&email).await?;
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
    if authed.ready.db.invited(id, &email, authed.now).await? {
        return Err(ApiError::conflict(
            "That email is already invited. Revoke the invitation to send a new one.",
        ));
    }
    let token = hywarp_auth::encode_token(&app.random::<32>()?);
    let invitation = authed
        .ready
        .db
        .create_invitation(&NewInvitation {
            workspace_id: id,
            email: &email,
            role,
            token_hash: &hywarp_auth::token_hash(&token),
            expires_at: authed.now + INVITATION_SECONDS,
            change: authed.change(),
        })
        .await?;
    let public_url = authed.ready.config.server.public_url.as_str();
    let text = format!(
        "{inviter} ({inviter_email}) invited you to join {organization} on {app_name} as {role}.\n\n\
         Accept within a week here:\n\n\
         {public_url}/invite?token={token}\n\n\
         If you do not want to join, ignore this email.\n",
        inviter = authed.user.name,
        inviter_email = authed.user.email,
        organization = workspace.name,
        app_name = crate::APP_NAME,
        role = role.as_str(),
    );
    crate::email::send_later(mail, email, "You are invited to an organization", text);
    record(
        &authed,
        "invitation.created",
        &format!("invitation:{}", invitation.id),
    )
    .await;
    tracing::info!(
        by = authed.user.id,
        workspace_id = id,
        invitation_id = invitation.id,
        "invitation sent"
    );
    Ok((StatusCode::CREATED, Json(invitation_json(&invitation))).into_response())
}

/// `DELETE /api/v1/organizations/{id}/invitations/{invitation_id}`:
/// admins and owners revoke an invitation not accepted yet; one to Owner
/// only Owners.
pub(crate) async fn revoke(
    authed: Authed,
    Path((id, invitation_id)): Path<(i64, i64)>,
) -> Result<Response, ApiError> {
    let workspace = managed(&authed, id).await?;
    let invitation = authed
        .ready
        .db
        .invitation(invitation_id)
        .await?
        .filter(|invitation| invitation.workspace_id == id && invitation.accepted_at.is_none())
        .ok_or_else(ApiError::not_found)?;
    if invitation.role > workspace.role {
        return Err(ApiError::forbidden(
            "Only owners can revoke an invitation to owner.",
        ));
    }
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
        "invitation.revoked",
        &format!("invitation:{invitation_id}"),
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
        "member.joined",
        &format!("organization:{id}:user:{}", authed.user.id),
    )
    .await;
    tracing::info!(
        user_id = authed.user.id,
        workspace_id = id,
        "invitation accepted"
    );
    get_one(authed, Path(id)).await
}
