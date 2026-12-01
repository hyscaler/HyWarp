// SPDX-License-Identifier: AGPL-3.0-or-later

//! Organizations, their members and invitations
//! (docs/adr/0011-organizations.md, docs/adr/0012-organization-details.md).
//!
//! Nothing here checks who asks: callers check the user's
//! [`WorkspaceRole`] first. What the database itself guarantees is kept
//! here: a slug is unique among live workspaces, a user has at most one
//! live membership of a workspace, an invitation is used once, and an
//! organization never loses its last Owner through a role change or a
//! removal, even when two of them run at once, and deleting its last
//! Owner's account hands it on in the same write.

use crate::links::{WorkspaceRow, workspace_columns};
use crate::{Change, Db, DbError, LinkDefaults, Workspace, WorkspaceKind, WorkspaceRole};

/// What creating an organization needs, already checked.
#[derive(Clone, Copy, Debug)]
pub struct NewOrganization<'a> {
    /// Display name.
    pub name: &'a str,
    /// Its slug.
    pub slug: &'a str,
}

/// Changes to an organization; `None` leaves a field as it is.
#[derive(Clone, Copy, Debug, Default)]
pub struct OrganizationPatch<'a> {
    /// New name.
    pub name: Option<&'a str>,
    /// New slug.
    pub slug: Option<&'a str>,
    /// New description; empty to say nothing.
    pub description: Option<&'a str>,
}

/// An organization's logo: bytes the caller found to be an image of
/// `content_type`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logo {
    /// The image, as uploaded.
    pub bytes: Vec<u8>,
    /// The type the caller found in the bytes, such as `image/png`.
    pub content_type: String,
    /// The SHA-256 of the bytes, in hex.
    pub hash: String,
}

#[derive(sqlx::FromRow)]
struct LogoRow {
    logo: Vec<u8>,
    logo_type: String,
    logo_hash: String,
}

/// A soft-deleted organization, as one of its Owners sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletedWorkspace {
    /// The organization as it was.
    pub workspace: Workspace,
    /// Unix seconds.
    pub deleted_at: i64,
    /// Who deleted it.
    pub deleted_by: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct DeletedWorkspaceRow {
    #[sqlx(flatten)]
    workspace: WorkspaceRow,
    deleted_at: i64,
    deleted_by: Option<i64>,
}

impl From<DeletedWorkspaceRow> for DeletedWorkspace {
    fn from(row: DeletedWorkspaceRow) -> DeletedWorkspace {
        DeletedWorkspace {
            workspace: row.workspace.into(),
            deleted_at: row.deleted_at,
            deleted_by: row.deleted_by,
        }
    }
}

/// What deleting a user did to the organizations they were the only live
/// Owner of (ADR 0012).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Succession {
    /// `(organization, user)`: the member made Owner in their place.
    pub promoted: Vec<(i64, i64)>,
    /// Organizations with no other live member, deleted softly with them.
    pub deleted: Vec<i64>,
    /// Organizations left with Viewers only, for a site admin to repair.
    pub ownerless: Vec<i64>,
}

/// A live organization, as a site admin sees it: no role, no links.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Organization {
    /// Its ID.
    pub id: i64,
    /// Display name.
    pub name: String,
    /// Its slug.
    pub slug: Option<String>,
    /// Unix seconds.
    pub created_at: i64,
}

/// What a site admin's [`Db::appoint_owner`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appointment {
    /// The member is Owner now.
    Done,
    /// The organization has a live Owner already: nothing changed.
    HasOwner,
    /// No such live organization, or no such live member of it.
    NotFound,
}

/// One version of a workspace: its state after a change (ADR 0009).
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct WorkspaceVersion {
    /// 1 for the creation, then one more per change.
    pub version: i64,
    /// `created`, `updated`, `deleted` or `restored`.
    pub change_type: String,
    /// Unix seconds.
    pub changed_at: i64,
    /// Who changed it.
    pub changed_by: Option<i64>,
    /// Name then.
    pub name: String,
    /// Slug then.
    pub slug: Option<String>,
    /// Description then.
    pub description: String,
    /// The SHA-256 of the logo then, in hex.
    pub logo_hash: Option<String>,
    /// The default expiry in days then (docs/adr/0025-link-defaults.md).
    pub default_expiry_days: Option<i64>,
    /// Whether new links were mobile-only by default then.
    #[sqlx(try_from = "i64")]
    pub default_mobile_only: crate::Flag,
    /// Whether Members chose slugs then.
    #[sqlx(try_from = "i64")]
    pub members_custom_slugs: crate::Flag,
}

/// A live member of a workspace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The user.
    pub user_id: i64,
    /// Their email.
    pub email: String,
    /// Their name.
    pub name: String,
    /// Their role.
    pub role: WorkspaceRole,
    /// Unix seconds they joined.
    pub created_at: i64,
    /// Unix seconds of the last change.
    pub updated_at: i64,
    /// Who added them.
    pub created_by: Option<i64>,
    /// Who changed the membership last.
    pub updated_by: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct MemberRow {
    user_id: i64,
    email: String,
    name: String,
    role: String,
    created_at: i64,
    updated_at: i64,
    created_by: Option<i64>,
    updated_by: Option<i64>,
}

impl From<MemberRow> for Member {
    fn from(row: MemberRow) -> Member {
        Member {
            user_id: row.user_id,
            email: row.email,
            name: row.name,
            // The CHECK constraint allows nothing else.
            role: WorkspaceRole::parse(&row.role).unwrap_or(WorkspaceRole::Viewer),
            created_at: row.created_at,
            updated_at: row.updated_at,
            created_by: row.created_by,
            updated_by: row.updated_by,
        }
    }
}

/// One version of a membership.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct MemberVersion {
    /// 1 for joining, then one more per change.
    pub version: i64,
    /// `created`, `updated` or `deleted`.
    pub change_type: String,
    /// Unix seconds.
    pub changed_at: i64,
    /// Who changed it.
    pub changed_by: Option<i64>,
    /// The member.
    pub user_id: i64,
    /// Their role then.
    pub role: String,
}

/// An invitation that is not revoked, to a live organization. Its token
/// is never read back: only its hash is stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    /// Its ID.
    pub id: i64,
    /// The organization.
    pub workspace_id: i64,
    /// The organization's name.
    pub workspace_name: String,
    /// The organization's slug.
    pub workspace_slug: Option<String>,
    /// Who is invited, lower-cased.
    pub email: String,
    /// The role they get.
    pub role: WorkspaceRole,
    /// Unix seconds.
    pub created_at: i64,
    /// Who invited.
    pub created_by: Option<i64>,
    /// Unix seconds it stops working at.
    pub expires_at: i64,
    /// Unix seconds it was accepted at; `None` until then.
    pub accepted_at: Option<i64>,
    /// Unix seconds its link last went out; `None` when that was not kept.
    pub sent_at: Option<i64>,
    /// What became of that: [`SEND_PENDING`], [`SEND_SENT`] or
    /// [`SEND_FAILED`] by email, [`SEND_LINK`] when the link was handed to
    /// the inviter.
    pub send_status: Option<String>,
}

/// The email is on its way.
pub const SEND_PENDING: &str = "pending";
/// The mail server took the email.
pub const SEND_SENT: &str = "sent";
/// The email could not be sent.
pub const SEND_FAILED: &str = "failed";
/// No email: the inviter got the link to pass on.
pub const SEND_LINK: &str = "link";

impl Invitation {
    /// Whether it can still be accepted at `now`.
    pub fn is_pending(&self, now: i64) -> bool {
        self.accepted_at.is_none() && self.expires_at > now
    }
}

#[derive(sqlx::FromRow)]
struct InvitationRow {
    id: i64,
    workspace_id: i64,
    workspace_name: String,
    workspace_slug: Option<String>,
    email: String,
    role: String,
    created_at: i64,
    created_by: Option<i64>,
    expires_at: i64,
    accepted_at: Option<i64>,
    sent_at: Option<i64>,
    send_status: Option<String>,
}

impl From<InvitationRow> for Invitation {
    fn from(row: InvitationRow) -> Invitation {
        Invitation {
            id: row.id,
            workspace_id: row.workspace_id,
            workspace_name: row.workspace_name,
            workspace_slug: row.workspace_slug,
            email: row.email,
            // The CHECK constraint allows nothing else.
            role: WorkspaceRole::parse(&row.role).unwrap_or(WorkspaceRole::Viewer),
            created_at: row.created_at,
            created_by: row.created_by,
            expires_at: row.expires_at,
            accepted_at: row.accepted_at,
            sent_at: row.sent_at,
            send_status: row.send_status,
        }
    }
}

/// What making an invitation needs, already checked.
#[derive(Clone, Debug)]
pub struct NewInvitation<'a> {
    /// The organization.
    pub workspace_id: i64,
    /// Who is invited; stored lower-cased.
    pub email: &'a str,
    /// The role they get.
    pub role: WorkspaceRole,
    /// SHA-256 of the token.
    pub token_hash: &'a str,
    /// Unix seconds it stops working at.
    pub expires_at: i64,
    /// How its link goes out: [`SEND_PENDING`] or [`SEND_LINK`].
    pub send_status: &'a str,
    /// When, and by whom.
    pub change: Change,
}

/// What sending an invitation again needs.
#[derive(Clone, Debug)]
pub struct Resend<'a> {
    /// SHA-256 of the new token; the old one stops working.
    pub token_hash: &'a str,
    /// Unix seconds it stops working at.
    pub expires_at: i64,
    /// How its link goes out: [`SEND_PENDING`] or [`SEND_LINK`].
    pub send_status: &'a str,
}

/// The columns of a [`MemberRow`], for `concat!`.
macro_rules! member_select {
    () => {
        "SELECT m.user_id, u.email, u.name, m.role, m.created_at, m.updated_at, m.created_by, \
         m.updated_by FROM workspace_members m JOIN users u ON u.id = m.user_id \
         WHERE m.deleted_at IS NULL AND u.deleted_at IS NULL"
    };
}

/// The columns of an [`InvitationRow`], for `concat!`: invitations that
/// are not revoked, to live organizations.
macro_rules! invitation_select {
    () => {
        "SELECT i.id, i.workspace_id, w.name AS workspace_name, w.slug AS workspace_slug, \
         i.email, i.role, i.created_at, i.created_by, i.expires_at, i.accepted_at, i.sent_at, \
         i.send_status FROM invitations i JOIN workspaces w ON w.id = i.workspace_id \
         WHERE i.deleted_at IS NULL AND w.deleted_at IS NULL"
    };
}

/// How many live Owners with live accounts a workspace has, as a subquery
/// of the workspace's ID: a parameter such as `"$7"`, or a column.
macro_rules! owners {
    ($workspace:literal) => {
        concat!(
            "(SELECT COUNT(*) FROM workspace_members o JOIN users ou ON ou.id = o.user_id \
             WHERE o.workspace_id = ",
            $workspace,
            " AND o.role = 'owner' AND o.deleted_at IS NULL AND ou.deleted_at IS NULL)"
        )
    };
}

impl Db {
    /// Creates an organization with `owner` as its Owner;
    /// [`DbError::Conflict`] when a live workspace has the slug.
    pub async fn create_organization(
        &self,
        new: &NewOrganization<'_>,
        owner: i64,
        change: &Change,
    ) -> Result<Workspace, DbError> {
        let created = async {
            let mut tx = self.pool.begin().await?;
            let id = self
                .create_organization_in(&mut tx, new, owner, change)
                .await?;
            tx.commit().await.map(|()| id)
        };
        created
            .await
            .map(|id| Workspace {
                id,
                kind: WorkspaceKind::Organization,
                name: new.name.to_string(),
                slug: Some(new.slug.to_string()),
                role: WorkspaceRole::Owner,
                created_at: change.at,
                description: String::new(),
                logo_hash: None,
                link_defaults: Some(LinkDefaults::default()),
            })
            .map_err(DbError::from)
    }

    /// Creates an organization inside a write: its ID.
    pub(crate) async fn create_organization_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        new: &NewOrganization<'_>,
        owner: i64,
        change: &Change,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO workspaces (kind, name, slug, created_at, updated_at, created_by, \
             updated_by) VALUES ('organization', $1, $2, $3, $4, $5, $6)",
        ))
        .bind(new.name)
        .bind(new.slug)
        .bind(change.at)
        .bind(change.at)
        .bind(change.by)
        .bind(change.by)
        .execute(&mut **tx)
        .await?;
        let id: i64 = sqlx::query_scalar(
            self.sql("SELECT id FROM workspaces WHERE slug = $1 AND deleted_at IS NULL"),
        )
        .bind(new.slug)
        .fetch_one(&mut **tx)
        .await?;
        self.keep_workspace_version(tx, id, "created", change)
            .await?;
        self.add_member_in(tx, id, owner, WorkspaceRole::Owner, change)
            .await
            .map(|()| id)
    }

    /// A live workspace `user_id` is a live member of, with their role.
    pub async fn workspace(&self, id: i64, user_id: i64) -> Result<Option<Workspace>, DbError> {
        sqlx::query_as::<_, WorkspaceRow>(self.sql(concat!(
            workspace_columns!(),
            " FROM workspaces w JOIN workspace_members m ON m.workspace_id = w.id \
             WHERE w.id = $1 AND m.user_id = $2 AND m.deleted_at IS NULL AND w.deleted_at IS NULL",
        )))
        .bind(id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(Workspace::from))
        .map_err(DbError::from)
    }

    /// Whether a live workspace has this slug.
    pub async fn organization_slug_taken(&self, slug: &str) -> Result<bool, DbError> {
        sqlx::query_scalar::<_, i64>(
            self.sql("SELECT COUNT(*) FROM workspaces WHERE slug = $1 AND deleted_at IS NULL"),
        )
        .bind(slug)
        .fetch_one(&self.pool)
        .await
        .map(|count| count > 0)
        .map_err(DbError::from)
    }

    /// Applies `patch` to a live organization; `false` when there is none,
    /// [`DbError::Conflict`] when a live workspace has the new slug.
    pub async fn update_organization(
        &self,
        id: i64,
        patch: &OrganizationPatch<'_>,
        change: &Change,
    ) -> Result<bool, DbError> {
        let updated = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE workspaces SET name = COALESCE($1, name), slug = COALESCE($2, slug), \
                 description = COALESCE($3, description), updated_at = $4, updated_by = $5 \
                 WHERE id = $6 AND kind = 'organization' AND deleted_at IS NULL",
            ))
            .bind(patch.name)
            .bind(patch.slug)
            .bind(patch.description)
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            // A personal workspace is not updated, and gets no version.
            let updated = done.rows_affected() > 0;
            if updated {
                self.keep_workspace_version(&mut tx, id, "updated", change)
                    .await?;
            }
            tx.commit().await.map(|()| updated)
        };
        updated.await.map_err(DbError::from)
    }

    /// Sets a live organization's link defaults
    /// (docs/adr/0025-link-defaults.md); `false` when there is none.
    pub async fn set_link_defaults(
        &self,
        id: i64,
        defaults: &LinkDefaults,
        change: &Change,
    ) -> Result<bool, DbError> {
        let updated = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE workspaces SET default_expiry_days = $1, default_mobile_only = $2, \
                 members_custom_slugs = $3, updated_at = $4, updated_by = $5 \
                 WHERE id = $6 AND kind = 'organization' AND deleted_at IS NULL",
            ))
            .bind(defaults.expiry_days)
            .bind(i64::from(defaults.mobile_only))
            .bind(i64::from(defaults.members_custom_slugs))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            let updated = done.rows_affected() > 0;
            if updated {
                self.keep_workspace_version(&mut tx, id, "updated", change)
                    .await?;
            }
            tx.commit().await.map(|()| updated)
        };
        updated.await.map_err(DbError::from)
    }

    /// Deletes a live organization softly: its links stop redirecting and
    /// its slug is free. `false` when there is none.
    pub async fn delete_organization(&self, id: i64, change: &Change) -> Result<bool, DbError> {
        let deleted = async {
            let mut tx = self.pool.begin().await?;
            // Nothing deleted: dropping the write takes the version back.
            if self.delete_organization_in(&mut tx, id, change).await? {
                tx.commit().await.map(|()| true)
            } else {
                Ok(false)
            }
        };
        deleted.await.map_err(DbError::from)
    }

    /// Deletes a live organization softly inside a write, and keeps the
    /// version; `false` when there is none.
    async fn delete_organization_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        change: &Change,
    ) -> Result<bool, sqlx::Error> {
        self.keep_workspace_version(tx, id, "deleted", change)
            .await?;
        sqlx::query(self.sql(
            "UPDATE workspaces SET deleted_at = $1, deleted_by = $2, deleted_id = id \
             WHERE id = $3 AND kind = 'organization' AND deleted_at IS NULL",
        ))
        .bind(change.at)
        .bind(change.by)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map(|done| done.rows_affected() > 0)
    }

    /// Hands on the organizations `user_id` was the only live Owner of,
    /// inside the write that deletes them, after their row is marked
    /// deleted (ADR 0012). Each organization is locked first, in ID order
    /// so two such writes cannot wait on each other, then counted again:
    /// its longest-standing live Admin, else Member, becomes Owner; with
    /// no other live member it is deleted softly; with Viewers only it is
    /// left for a site admin to repair.
    pub(crate) async fn hand_on_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        user_id: i64,
        change: &Change,
    ) -> Result<Succession, sqlx::Error> {
        let owned: Vec<i64> = sqlx::query_scalar(self.sql(
            "SELECT m.workspace_id FROM workspace_members m \
             JOIN workspaces w ON w.id = m.workspace_id \
             WHERE m.user_id = $1 AND m.role = 'owner' AND m.deleted_at IS NULL \
             AND w.kind = 'organization' AND w.deleted_at IS NULL ORDER BY m.workspace_id",
        ))
        .bind(user_id)
        .fetch_all(&mut **tx)
        .await?;
        let mut succession = Succession::default();
        for workspace_id in owned {
            self.lock_workspace(tx, workspace_id).await?;
            // Counted after the lock: the Owners left, the heir, and the
            // live members left.
            let (owners, heir, members) =
                sqlx::query_as::<_, (i64, Option<i64>, i64)>(self.sql(concat!(
                    "SELECT ",
                    owners!("w.id"),
                    ", (SELECT m.user_id FROM workspace_members m \
                     JOIN users u ON u.id = m.user_id \
                     WHERE m.workspace_id = w.id AND m.role IN ('admin', 'member') \
                     AND m.deleted_at IS NULL AND u.deleted_at IS NULL \
                     ORDER BY CASE m.role WHEN 'admin' THEN 0 ELSE 1 END, m.created_at, m.id \
                     LIMIT 1), \
                     (SELECT COUNT(*) FROM workspace_members m JOIN users u ON u.id = m.user_id \
                     WHERE m.workspace_id = w.id AND m.deleted_at IS NULL AND u.deleted_at IS NULL) \
                     FROM workspaces w WHERE w.id = $1 AND w.deleted_at IS NULL",
                )))
                .bind(workspace_id)
                .fetch_one(&mut **tx)
                .await?;
            if owners > 0 {
                continue;
            }
            if let Some(heir) = heir {
                self.make_owner_in(tx, workspace_id, heir, change).await?;
                succession.promoted.push((workspace_id, heir));
            } else if members > 0 {
                succession.ownerless.push(workspace_id);
            } else {
                self.delete_organization_in(tx, workspace_id, change)
                    .await?;
                succession.deleted.push(workspace_id);
            }
        }
        Ok(succession)
    }

    /// Makes a live member Owner inside a write, and keeps the version.
    async fn make_owner_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        workspace_id: i64,
        user_id: i64,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "UPDATE workspace_members SET role = 'owner', updated_at = $1, updated_by = $2 \
             WHERE workspace_id = $3 AND user_id = $4 AND deleted_at IS NULL",
        ))
        .bind(change.at)
        .bind(change.by)
        .bind(workspace_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
        self.keep_member_version(tx, workspace_id, user_id, "updated", change)
            .await
    }

    /// The live organizations without a live Owner whose account is live,
    /// by name: those a site admin repairs.
    pub async fn ownerless_organizations(&self) -> Result<Vec<Organization>, DbError> {
        sqlx::query_as::<_, Organization>(self.sql(concat!(
            "SELECT w.id, w.name, w.slug, w.created_at FROM workspaces w \
             WHERE w.kind = 'organization' AND w.deleted_at IS NULL AND ",
            owners!("w.id"),
            " = 0 ORDER BY w.name, w.id",
        )))
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// A site admin makes a live member of a live organization its Owner,
    /// only while it has no live Owner (ADR 0012).
    pub async fn appoint_owner(
        &self,
        workspace_id: i64,
        user_id: i64,
        change: &Change,
    ) -> Result<Appointment, DbError> {
        let appointed = async {
            let mut tx = self.pool.begin().await?;
            self.lock_workspace(&mut tx, workspace_id).await?;
            // Counted after the lock: whether they are a member, and the
            // Owners.
            let found = sqlx::query_as::<_, (i64, i64)>(self.sql(concat!(
                "SELECT (SELECT COUNT(*) FROM workspace_members m \
                 JOIN users u ON u.id = m.user_id WHERE m.workspace_id = w.id \
                 AND m.user_id = $1 AND m.deleted_at IS NULL AND u.deleted_at IS NULL), ",
                owners!("w.id"),
                " FROM workspaces w WHERE w.id = $2 AND w.kind = 'organization' \
                 AND w.deleted_at IS NULL",
            )))
            .bind(user_id)
            .bind(workspace_id)
            .fetch_optional(&mut *tx)
            .await?;
            match found {
                Some((member, 0)) if member > 0 => {}
                Some((member, _)) if member > 0 => return Ok(Appointment::HasOwner),
                _ => return Ok(Appointment::NotFound),
            }
            self.make_owner_in(&mut tx, workspace_id, user_id, change)
                .await?;
            tx.commit().await.map(|()| Appointment::Done)
        };
        appointed.await.map_err(DbError::from)
    }

    /// The deleted organizations `user_id` is a live Owner of, most
    /// recently deleted first.
    pub async fn deleted_organizations(
        &self,
        user_id: i64,
    ) -> Result<Vec<DeletedWorkspace>, DbError> {
        sqlx::query_as::<_, DeletedWorkspaceRow>(self.sql(concat!(
            workspace_columns!(),
            ", w.deleted_at, w.deleted_by FROM workspaces w \
             JOIN workspace_members m ON m.workspace_id = w.id \
             WHERE m.user_id = $1 AND m.role = 'owner' AND m.deleted_at IS NULL \
             AND w.deleted_at IS NOT NULL ORDER BY w.deleted_at DESC, w.id DESC",
        )))
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(DeletedWorkspace::from).collect())
        .map_err(DbError::from)
    }

    /// Restores a deleted organization; `false` when there is no such
    /// deleted organization, [`DbError::Conflict`] when a live workspace
    /// has taken its slug since.
    pub async fn restore_organization(&self, id: i64, change: &Change) -> Result<bool, DbError> {
        let restored = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE workspaces SET deleted_at = NULL, deleted_by = NULL, deleted_id = 0, \
                 updated_at = $1, updated_by = $2 WHERE id = $3 AND deleted_at IS NOT NULL",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            // A workspace that was not deleted is not restored, and gets no
            // version.
            let restored = done.rows_affected() > 0;
            if restored {
                self.keep_workspace_version(&mut tx, id, "restored", change)
                    .await?;
            }
            tx.commit().await.map(|()| restored)
        };
        restored.await.map_err(DbError::from)
    }

    /// Every version of a workspace, oldest first.
    pub async fn workspace_history(&self, id: i64) -> Result<Vec<WorkspaceVersion>, DbError> {
        sqlx::query_as::<_, WorkspaceVersion>(self.sql(
            "SELECT version, change_type, changed_at, changed_by, name, slug, description, \
             logo_hash, default_expiry_days, default_mobile_only, members_custom_slugs \
             FROM workspaces_history WHERE workspace_id = $1 ORDER BY version",
        ))
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Keeps the live workspace's state after `change` as its next
    /// version. Inserts nothing when there is no such live workspace.
    pub(crate) async fn keep_workspace_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO workspaces_history (workspace_id, version, change_type, changed_at, \
             changed_by, kind, name, slug, description, logo_hash, default_expiry_days, \
             default_mobile_only, members_custom_slugs) \
             SELECT id, (SELECT COALESCE(MAX(version), 0) + 1 FROM workspaces_history \
             WHERE workspace_id = $1), $2, $3, $4, kind, name, slug, description, logo_hash, \
             default_expiry_days, default_mobile_only, members_custom_slugs FROM workspaces \
             WHERE id = $5 AND deleted_at IS NULL",
        ))
        .bind(id)
        .bind(kind)
        .bind(change.at)
        .bind(change.by)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map(drop)
    }

    /// Gives a live organization `logo`, or takes its logo away with
    /// `None`; `false` when there is no such organization.
    pub async fn set_logo(
        &self,
        id: i64,
        logo: Option<&Logo>,
        change: &Change,
    ) -> Result<bool, DbError> {
        let set = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE workspaces SET logo = $1, logo_type = $2, logo_hash = $3, updated_at = $4, \
                 updated_by = $5 WHERE id = $6 AND kind = 'organization' AND deleted_at IS NULL",
            ))
            .bind(logo.map(|logo| logo.bytes.as_slice()))
            .bind(logo.map(|logo| logo.content_type.as_str()))
            .bind(logo.map(|logo| logo.hash.as_str()))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            let set = done.rows_affected() > 0;
            if set {
                self.keep_workspace_version(&mut tx, id, "updated", change)
                    .await?;
            }
            tx.commit().await.map(|()| set)
        };
        set.await.map_err(DbError::from)
    }

    /// A live workspace's logo; `None` when it has none.
    pub async fn logo(&self, id: i64) -> Result<Option<Logo>, DbError> {
        sqlx::query_as::<_, LogoRow>(self.sql(
            "SELECT logo, logo_type, logo_hash FROM workspaces \
             WHERE id = $1 AND deleted_at IS NULL AND logo IS NOT NULL",
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map(|row| {
            row.map(|row| Logo {
                bytes: row.logo,
                content_type: row.logo_type,
                hash: row.logo_hash,
            })
        })
        .map_err(DbError::from)
    }

    /// A page of a workspace's live members with live accounts, in the
    /// order of [`Db::members`], whose name or email matches `search`
    /// without regard to case, and their total.
    pub async fn members_page(
        &self,
        workspace_id: i64,
        search: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Member>, i64), DbError> {
        let pattern = crate::links::like_pattern(search);
        let rows = sqlx::query_as::<_, MemberRow>(self.sql(concat!(
            member_select!(),
            " AND m.workspace_id = $1 \
             AND (LOWER(u.name) LIKE $2 ESCAPE '!' OR LOWER(u.email) LIKE $3 ESCAPE '!') \
             ORDER BY CASE m.role WHEN 'owner' THEN 0 \
             WHEN 'admin' THEN 1 WHEN 'member' THEN 2 ELSE 3 END, u.name, u.id LIMIT $4 OFFSET $5",
        )))
        .bind(workspace_id)
        .bind(&pattern)
        .bind(&pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await;
        let total = sqlx::query_scalar(self.sql(
            "SELECT COUNT(*) FROM workspace_members m JOIN users u ON u.id = m.user_id \
             WHERE m.deleted_at IS NULL AND u.deleted_at IS NULL AND m.workspace_id = $1 \
             AND (LOWER(u.name) LIKE $2 ESCAPE '!' OR LOWER(u.email) LIKE $3 ESCAPE '!')",
        ))
        .bind(workspace_id)
        .bind(&pattern)
        .bind(&pattern)
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from);
        rows.map_err(DbError::from).and_then(|rows| {
            total.map(|total| (rows.into_iter().map(Member::from).collect(), total))
        })
    }

    /// The live members of a workspace with live accounts, by role from
    /// Owner down, then by name.
    pub async fn members(&self, workspace_id: i64) -> Result<Vec<Member>, DbError> {
        sqlx::query_as::<_, MemberRow>(self.sql(concat!(
            member_select!(),
            " AND m.workspace_id = $1 ORDER BY CASE m.role WHEN 'owner' THEN 0 \
             WHEN 'admin' THEN 1 WHEN 'member' THEN 2 ELSE 3 END, u.name, u.id",
        )))
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(Member::from).collect())
        .map_err(DbError::from)
    }

    /// A live member of a workspace, with a live account.
    pub async fn member(&self, workspace_id: i64, user_id: i64) -> Result<Option<Member>, DbError> {
        sqlx::query_as::<_, MemberRow>(self.sql(concat!(
            member_select!(),
            " AND m.workspace_id = $1 AND m.user_id = $2",
        )))
        .bind(workspace_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(Member::from))
        .map_err(DbError::from)
    }

    /// Gives a live member `role`; `false` when there is no such member,
    /// or they are the last Owner and `role` is not Owner.
    pub async fn set_member_role(
        &self,
        workspace_id: i64,
        user_id: i64,
        role: WorkspaceRole,
        change: &Change,
    ) -> Result<bool, DbError> {
        let set = async {
            let mut tx = self.pool.begin().await?;
            self.lock_workspace(&mut tx, workspace_id).await?;
            let set = self
                .set_member_role_in(&mut tx, workspace_id, user_id, role, change)
                .await?;
            tx.commit().await.map(|()| set)
        };
        set.await.map_err(DbError::from)
    }

    /// Gives a live member `role` inside a write that holds the workspace,
    /// and keeps the version; `false` when nothing changed.
    async fn set_member_role_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        workspace_id: i64,
        user_id: i64,
        role: WorkspaceRole,
        change: &Change,
    ) -> Result<bool, sqlx::Error> {
        let done = sqlx::query(self.sql(concat!(
            "UPDATE workspace_members SET role = $1, updated_at = $2, updated_by = $3 \
             WHERE workspace_id = $4 AND user_id = $5 AND deleted_at IS NULL \
             AND (role <> 'owner' OR $6 = 'owner' OR ",
            owners!("$7"),
            " > 1)",
        )))
        .bind(role.as_str())
        .bind(change.at)
        .bind(change.by)
        .bind(workspace_id)
        .bind(user_id)
        .bind(role.as_str())
        .bind(workspace_id)
        .execute(&mut **tx)
        .await?;
        let set = done.rows_affected() > 0;
        if set {
            self.keep_member_version(tx, workspace_id, user_id, "updated", change)
                .await?;
        }
        Ok(set)
    }

    /// Hands an organization from one Owner to another member in one
    /// write: `to` becomes Owner and `from` Admin. `false`, with nothing
    /// changed, when that would leave no Owner with a live account, as
    /// when `to` left in the meantime.
    pub async fn transfer_ownership(
        &self,
        workspace_id: i64,
        from: i64,
        to: i64,
        change: &Change,
    ) -> Result<bool, DbError> {
        let moved = async {
            let mut tx = self.pool.begin().await?;
            self.lock_workspace(&mut tx, workspace_id).await?;
            self.make_owner_in(&mut tx, workspace_id, to, change)
                .await?;
            // Refused: dropping the write takes the new Owner back.
            if self
                .set_member_role_in(&mut tx, workspace_id, from, WorkspaceRole::Admin, change)
                .await?
            {
                tx.commit().await.map(|()| true)
            } else {
                Ok(false)
            }
        };
        moved.await.map_err(DbError::from)
    }

    /// Removes a live member softly; `false` when there is no such member,
    /// or they are the last Owner. Their links stay with the workspace.
    pub async fn remove_member(
        &self,
        workspace_id: i64,
        user_id: i64,
        change: &Change,
    ) -> Result<bool, DbError> {
        let removed = async {
            let mut tx = self.pool.begin().await?;
            self.lock_workspace(&mut tx, workspace_id).await?;
            self.keep_member_version(&mut tx, workspace_id, user_id, "deleted", change)
                .await?;
            let done = sqlx::query(self.sql(concat!(
                "UPDATE workspace_members SET deleted_at = $1, deleted_by = $2, deleted_id = id \
                 WHERE workspace_id = $3 AND user_id = $4 AND deleted_at IS NULL \
                 AND (role <> 'owner' OR ",
                owners!("$5"),
                " > 1)",
            )))
            .bind(change.at)
            .bind(change.by)
            .bind(workspace_id)
            .bind(user_id)
            .bind(workspace_id)
            .execute(&mut *tx)
            .await?;
            // Nothing removed: dropping the write takes the version back.
            if done.rows_affected() > 0 {
                tx.commit().await.map(|()| true)
            } else {
                Ok(false)
            }
        };
        removed.await.map_err(DbError::from)
    }

    /// Holds the workspace's row until the write ends, so writes that can
    /// take away an Owner run one after another per workspace. Without it,
    /// PostgreSQL's READ COMMITTED lets two of them each count the Owner the
    /// other is taking away, and both succeed; after the wait, the next
    /// statement counts what the earlier write committed. SQLite writes one
    /// at a time anyway, and the update changes nothing.
    async fn lock_workspace(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        workspace_id: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql("UPDATE workspaces SET updated_at = updated_at WHERE id = $1"))
            .bind(workspace_id)
            .execute(&mut **tx)
            .await
            .map(drop)
    }

    /// Every version of every membership of a workspace, oldest first.
    pub async fn member_history(&self, workspace_id: i64) -> Result<Vec<MemberVersion>, DbError> {
        sqlx::query_as::<_, MemberVersion>(self.sql(
            "SELECT version, change_type, changed_at, changed_by, user_id, role \
             FROM workspace_members_history WHERE workspace_id = $1 ORDER BY id",
        ))
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Adds a live member inside a write, and keeps its first version.
    pub(crate) async fn add_member_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        workspace_id: i64,
        user_id: i64,
        role: WorkspaceRole,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO workspace_members (workspace_id, user_id, role, created_at, updated_at, \
             created_by, updated_by) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        ))
        .bind(workspace_id)
        .bind(user_id)
        .bind(role.as_str())
        .bind(change.at)
        .bind(change.at)
        .bind(change.by)
        .bind(change.by)
        .execute(&mut **tx)
        .await?;
        self.keep_member_version(tx, workspace_id, user_id, "created", change)
            .await
    }

    /// Keeps the live membership's state after `change` as its next
    /// version. Inserts nothing when there is no such live membership.
    async fn keep_member_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        workspace_id: i64,
        user_id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO workspace_members_history (member_id, version, change_type, changed_at, \
             changed_by, workspace_id, user_id, role) \
             SELECT m.id, (SELECT COALESCE(MAX(h.version), 0) + 1 FROM workspace_members_history h \
             WHERE h.member_id = m.id), $1, $2, $3, m.workspace_id, m.user_id, m.role \
             FROM workspace_members m \
             WHERE m.workspace_id = $4 AND m.user_id = $5 AND m.deleted_at IS NULL",
        ))
        .bind(kind)
        .bind(change.at)
        .bind(change.by)
        .bind(workspace_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await
        .map(drop)
    }

    /// Makes an invitation and answers it as listed.
    pub async fn create_invitation(&self, new: &NewInvitation<'_>) -> Result<Invitation, DbError> {
        let email = new.email.trim().to_lowercase();
        let created = async {
            let mut tx = self.pool.begin().await?;
            sqlx::query(self.sql(
                "INSERT INTO invitations (workspace_id, email, role, token_hash, expires_at, \
                 sent_at, send_status, created_at, updated_at, created_by, updated_by) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            ))
            .bind(new.workspace_id)
            .bind(&email)
            .bind(new.role.as_str())
            .bind(new.token_hash)
            .bind(new.expires_at)
            .bind(new.change.at)
            .bind(new.send_status)
            .bind(new.change.at)
            .bind(new.change.at)
            .bind(new.change.by)
            .bind(new.change.by)
            .execute(&mut *tx)
            .await?;
            let row = sqlx::query_as::<_, InvitationRow>(
                self.sql(concat!(invitation_select!(), " AND i.token_hash = $1",)),
            )
            .bind(new.token_hash)
            .fetch_one(&mut *tx)
            .await?;
            self.keep_invitation_version(&mut tx, row.id, "created", &new.change)
                .await?;
            tx.commit().await.map(|()| Invitation::from(row))
        };
        created.await.map_err(DbError::from)
    }

    /// Whether `email` has an invitation to the workspace that can still
    /// be accepted at `now`, other than the one with the ID `except` (0
    /// for none).
    pub async fn invited(
        &self,
        workspace_id: i64,
        email: &str,
        now: i64,
        except: i64,
    ) -> Result<bool, DbError> {
        sqlx::query_scalar::<_, i64>(self.sql(
            "SELECT COUNT(*) FROM invitations WHERE workspace_id = $1 AND email = $2 \
             AND accepted_at IS NULL AND deleted_at IS NULL AND expires_at > $3 AND id <> $4",
        ))
        .bind(workspace_id)
        .bind(email.trim().to_lowercase())
        .bind(now)
        .bind(except)
        .fetch_one(&self.pool)
        .await
        .map(|count| count > 0)
        .map_err(DbError::from)
    }

    /// A page of a workspace's invitations not accepted or revoked,
    /// expired ones too, newest first, and their total.
    pub async fn invitations_page(
        &self,
        workspace_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Invitation>, i64), DbError> {
        let rows = sqlx::query_as::<_, InvitationRow>(self.sql(concat!(
            invitation_select!(),
            " AND i.workspace_id = $1 AND i.accepted_at IS NULL ORDER BY i.id DESC \
             LIMIT $2 OFFSET $3",
        )))
        .bind(workspace_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await;
        let total = sqlx::query_scalar(self.sql(
            "SELECT COUNT(*) FROM invitations i JOIN workspaces w ON w.id = i.workspace_id \
             WHERE i.deleted_at IS NULL AND w.deleted_at IS NULL AND i.workspace_id = $1 \
             AND i.accepted_at IS NULL",
        ))
        .bind(workspace_id)
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from);
        rows.map_err(DbError::from).and_then(|rows| {
            total.map(|total| (rows.into_iter().map(Invitation::from).collect(), total))
        })
    }

    /// Gives an invitation not accepted or revoked a new token and expiry,
    /// so its old link stops working; `false` when there is none.
    pub async fn resend_invitation(
        &self,
        id: i64,
        resend: &Resend<'_>,
        change: &Change,
    ) -> Result<bool, DbError> {
        let resent = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE invitations SET token_hash = $1, expires_at = $2, sent_at = $3, \
                 send_status = $4, updated_at = $5, updated_by = $6 \
                 WHERE id = $7 AND accepted_at IS NULL AND deleted_at IS NULL",
            ))
            .bind(resend.token_hash)
            .bind(resend.expires_at)
            .bind(change.at)
            .bind(resend.send_status)
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            let resent = done.rows_affected() > 0;
            if resent {
                self.keep_invitation_version(&mut tx, id, "resent", change)
                    .await?;
            }
            tx.commit().await.map(|()| resent)
        };
        resent.await.map_err(DbError::from)
    }

    /// Notes what became of the email carrying the token with this hash.
    /// An invitation sent again since has another hash and keeps its own
    /// status. Like a token's last use, this is no change to the record:
    /// it gets no version.
    pub async fn set_invitation_send_status(
        &self,
        id: i64,
        token_hash: &str,
        status: &str,
    ) -> Result<(), DbError> {
        sqlx::query(
            self.sql("UPDATE invitations SET send_status = $1 WHERE id = $2 AND token_hash = $3"),
        )
        .bind(status)
        .bind(id)
        .bind(token_hash)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(DbError::from)
    }

    /// An invitation by ID, unless revoked or its organization deleted.
    pub async fn invitation(&self, id: i64) -> Result<Option<Invitation>, DbError> {
        sqlx::query_as::<_, InvitationRow>(
            self.sql(concat!(invitation_select!(), " AND i.id = $1")),
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(Invitation::from))
        .map_err(DbError::from)
    }

    /// An invitation by the hash of its token, unless revoked or its
    /// organization deleted.
    pub async fn invitation_by_token(
        &self,
        token_hash: &str,
    ) -> Result<Option<Invitation>, DbError> {
        sqlx::query_as::<_, InvitationRow>(
            self.sql(concat!(invitation_select!(), " AND i.token_hash = $1")),
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(Invitation::from))
        .map_err(DbError::from)
    }

    /// Revokes an invitation not accepted yet; `false` when there is none.
    pub async fn revoke_invitation(&self, id: i64, change: &Change) -> Result<bool, DbError> {
        let revoked = async {
            let mut tx = self.pool.begin().await?;
            self.keep_invitation_version(&mut tx, id, "revoked", change)
                .await?;
            let done = sqlx::query(self.sql(
                "UPDATE invitations SET deleted_at = $1, deleted_by = $2, deleted_id = id \
                 WHERE id = $3 AND accepted_at IS NULL AND deleted_at IS NULL",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            // Nothing revoked: dropping the write takes the version back.
            if done.rows_affected() > 0 {
                tx.commit().await.map(|()| true)
            } else {
                Ok(false)
            }
        };
        revoked.await.map_err(DbError::from)
    }

    /// Uses `invitation` for `user_id`, who joins with its role; `false`
    /// when it is accepted, revoked or expired by `change.at`, its
    /// organization deleted, or it was sent to another email. [`DbError::Conflict`] when they are a member
    /// already.
    pub async fn accept_invitation(
        &self,
        invitation: &Invitation,
        user_id: i64,
        change: &Change,
    ) -> Result<bool, DbError> {
        let accepted = async {
            let mut tx = self.pool.begin().await?;
            let accepted = self
                .accept_invitation_in(&mut tx, invitation, user_id, change)
                .await?;
            if accepted {
                tx.commit().await.map(|()| true)
            } else {
                Ok(false)
            }
        };
        accepted.await.map_err(DbError::from)
    }

    /// Uses an invitation inside a write: `false` when it cannot be used.
    pub(crate) async fn accept_invitation_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        invitation: &Invitation,
        user_id: i64,
        change: &Change,
    ) -> Result<bool, sqlx::Error> {
        let done = sqlx::query(self.sql(
            "UPDATE invitations SET accepted_at = $1, accepted_by = $2, updated_at = $3, \
             updated_by = $4 WHERE id = $5 AND accepted_at IS NULL AND deleted_at IS NULL \
             AND expires_at > $6 \
             AND workspace_id IN (SELECT id FROM workspaces WHERE deleted_at IS NULL) \
             AND email = (SELECT email FROM users WHERE id = $7)",
        ))
        .bind(change.at)
        .bind(user_id)
        .bind(change.at)
        .bind(change.by)
        .bind(invitation.id)
        .bind(change.at)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        self.keep_invitation_version(tx, invitation.id, "accepted", change)
            .await?;
        self.add_member_in(
            tx,
            invitation.workspace_id,
            user_id,
            invitation.role,
            change,
        )
        .await
        .map(|()| true)
    }

    /// Keeps the invitation's state after `change` as its next version,
    /// never its token. Inserts nothing when it is revoked.
    async fn keep_invitation_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO invitations_history (invitation_id, version, change_type, changed_at, \
             changed_by, workspace_id, email, role) \
             SELECT id, (SELECT COALESCE(MAX(version), 0) + 1 FROM invitations_history \
             WHERE invitation_id = $1), $2, $3, $4, workspace_id, email, role FROM invitations \
             WHERE id = $5 AND deleted_at IS NULL",
        ))
        .bind(id)
        .bind(kind)
        .bind(change.at)
        .bind(change.by)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map(drop)
    }
}

#[cfg(test)]
mod tests;
