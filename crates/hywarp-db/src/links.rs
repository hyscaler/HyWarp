// SPDX-License-Identifier: AGPL-3.0-or-later

//! Workspaces, memberships and short links (docs/adr/0011-organizations.md).
//!
//! Every query on links names the workspace or link it reads, and callers
//! check the user's [`WorkspaceRole`] there before acting: nothing here
//! answers across workspaces except [`Db::link_target`], which serves the
//! public redirect.

use crate::{Change, Db, DbError, Flag};

/// What a workspace is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceKind {
    /// One user's own links, made with their account.
    Personal,
    /// A team's shared links.
    Organization,
}

impl WorkspaceKind {
    /// The stored name.
    pub fn as_str(self) -> &'static str {
        match self {
            WorkspaceKind::Personal => "personal",
            WorkspaceKind::Organization => "organization",
        }
    }
}

/// A member's role in a workspace. The owner of a personal workspace is
/// its [`Owner`](WorkspaceRole::Owner).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WorkspaceRole {
    /// Reads links and their statistics.
    Viewer,
    /// Creates links, and changes the ones they created.
    Member,
    /// Changes every link, and manages members.
    Admin,
    /// Everything an admin can, and the workspace itself.
    Owner,
}

impl WorkspaceRole {
    /// The stored name.
    pub fn as_str(self) -> &'static str {
        match self {
            WorkspaceRole::Owner => "owner",
            WorkspaceRole::Admin => "admin",
            WorkspaceRole::Member => "member",
            WorkspaceRole::Viewer => "viewer",
        }
    }

    /// The role with this stored name.
    pub fn parse(name: &str) -> Option<WorkspaceRole> {
        match name {
            "owner" => Some(WorkspaceRole::Owner),
            "admin" => Some(WorkspaceRole::Admin),
            "member" => Some(WorkspaceRole::Member),
            "viewer" => Some(WorkspaceRole::Viewer),
            _ => None,
        }
    }

    /// Whether this role creates links.
    pub fn can_create(self) -> bool {
        self >= WorkspaceRole::Member
    }

    /// Whether this role changes every link, whoever created it.
    pub fn can_change_any(self) -> bool {
        self >= WorkspaceRole::Admin
    }

    /// Whether `user_id` in this role may change a link `created_by` made:
    /// an admin or owner always, a member only their own, a viewer never.
    pub fn can_change(self, created_by: Option<i64>, user_id: i64) -> bool {
        self.can_change_any() || (self.can_create() && created_by == Some(user_id))
    }
}

/// What a new link in an organization gets when its request leaves a
/// field out (docs/adr/0025-link-defaults.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkDefaults {
    /// Days from creation to expiry; `None` for links that never expire.
    pub expiry_days: Option<i64>,
    /// Whether new links redirect only phones and tablets.
    pub mobile_only: bool,
    /// Whether Members choose slugs; Admins and Owners always may.
    pub members_custom_slugs: bool,
}

impl Default for LinkDefaults {
    /// What a new organization starts with: links as they were before
    /// defaults existed.
    fn default() -> LinkDefaults {
        LinkDefaults {
            expiry_days: None,
            mobile_only: false,
            members_custom_slugs: true,
        }
    }
}

/// A workspace, as one of its members sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    /// Its ID.
    pub id: i64,
    /// Personal or an organization.
    pub kind: WorkspaceKind,
    /// Display name.
    pub name: String,
    /// An organization's address; `None` for a personal workspace.
    pub slug: Option<String>,
    /// The member's role in it.
    pub role: WorkspaceRole,
    /// Unix seconds.
    pub created_at: i64,
    /// What an organization says about itself; empty when it says nothing.
    pub description: String,
    /// The SHA-256 of its logo, in hex; `None` without a logo.
    pub logo_hash: Option<String>,
    /// An organization's link defaults; `None` for a personal workspace,
    /// which has none.
    pub link_defaults: Option<LinkDefaults>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct WorkspaceRow {
    id: i64,
    kind: String,
    name: String,
    slug: Option<String>,
    role: String,
    created_at: i64,
    description: String,
    logo_hash: Option<String>,
    default_expiry_days: Option<i64>,
    default_mobile_only: i64,
    members_custom_slugs: i64,
}

impl From<WorkspaceRow> for Workspace {
    fn from(row: WorkspaceRow) -> Workspace {
        // The CHECK constraints allow nothing else.
        let kind = if row.kind == "personal" {
            WorkspaceKind::Personal
        } else {
            WorkspaceKind::Organization
        };
        let link_defaults = (kind == WorkspaceKind::Organization).then_some(LinkDefaults {
            expiry_days: row.default_expiry_days,
            mobile_only: row.default_mobile_only != 0,
            members_custom_slugs: row.members_custom_slugs != 0,
        });
        Workspace {
            id: row.id,
            kind,
            name: row.name,
            slug: row.slug,
            role: WorkspaceRole::parse(&row.role).unwrap_or(WorkspaceRole::Viewer),
            created_at: row.created_at,
            description: row.description,
            logo_hash: row.logo_hash,
            link_defaults,
        }
    }
}

/// A short link, live or deleted.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Link {
    /// Its ID.
    pub id: i64,
    /// The workspace it belongs to.
    pub workspace_id: i64,
    /// The path it answers at.
    pub slug: String,
    /// Where it redirects.
    pub target_url: String,
    /// What it is, for people; may be empty.
    pub title: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds of the last change.
    pub updated_at: i64,
    /// Who created it.
    pub created_by: Option<i64>,
    /// Who changed it last.
    pub updated_by: Option<i64>,
    /// Unix seconds it was deleted at; `None` while live.
    pub deleted_at: Option<i64>,
    /// Who deleted it.
    pub deleted_by: Option<i64>,
    /// Unix seconds it stops redirecting at; `None` for never.
    pub expires_at: Option<i64>,
    /// Unix seconds it was disabled at; `None` while enabled.
    pub disabled_at: Option<i64>,
    /// Whether only phones and tablets are redirected
    /// (docs/adr/0021-mobile-only-links.md).
    #[sqlx(try_from = "i64")]
    pub mobile_only: Flag,
    /// Clicks counted so far (docs/adr/0013-click-statistics.md).
    pub clicks: i64,
    /// Unix seconds a site admin took it down at; `None` unless a takedown
    /// is in force (docs/adr/0016-abuse-controls.md).
    pub taken_down_at: Option<i64>,
    /// Why it was taken down.
    pub takedown_reason: Option<String>,
}

/// What the public redirect needs to know about a link.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct LinkTarget {
    /// The link's ID.
    pub id: i64,
    /// Where it redirects.
    pub target_url: String,
    /// Unix seconds it stops redirecting at; `None` for never.
    pub expires_at: Option<i64>,
    /// Unix seconds it was disabled at; `None` while enabled.
    pub disabled_at: Option<i64>,
    /// Whether only phones and tablets are redirected
    /// (docs/adr/0021-mobile-only-links.md).
    #[sqlx(try_from = "i64")]
    pub mobile_only: Flag,
    /// Unix seconds a site admin took it down at; `None` unless a takedown
    /// is in force (docs/adr/0016-abuse-controls.md).
    pub taken_down_at: Option<i64>,
    /// The link's title; empty when it has none.
    pub title: String,
    /// The name of the organization the link is in; `None` in a personal
    /// workspace, whose name belongs to its owner.
    pub organization_name: Option<String>,
}

/// What creating a link needs, already checked.
#[derive(Clone, Debug)]
pub struct NewLink<'a> {
    /// Its workspace.
    pub workspace_id: i64,
    /// Its slug.
    pub slug: &'a str,
    /// Where it redirects.
    pub target_url: &'a str,
    /// Its title.
    pub title: &'a str,
    /// When it stops redirecting, if ever.
    pub expires_at: Option<i64>,
    /// When it was disabled, if it starts disabled.
    pub disabled_at: Option<i64>,
    /// Whether only phones and tablets are redirected.
    pub mobile_only: bool,
    /// Its tags, checked and without repeats; the ones the workspace does
    /// not have yet are created.
    pub tags: &'a [String],
    /// When, and by whom.
    pub change: Change,
}

/// What [`Db::import_links`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Imported {
    /// Every link was created.
    Created {
        /// The links, in order.
        links: Vec<Link>,
        /// The IDs of the tags the import created, in the order it made
        /// them.
        tags: Vec<i64>,
    },
    /// Nothing was created: live links have the slugs of the links at
    /// these indexes.
    Taken(Vec<usize>),
}

/// Changes to a link; `None` leaves a field as it is.
#[derive(Clone, Debug, Default)]
pub struct LinkPatch<'a> {
    /// New slug.
    pub slug: Option<&'a str>,
    /// New target.
    pub target_url: Option<&'a str>,
    /// New title.
    pub title: Option<&'a str>,
    /// New expiry: `Some(None)` clears it.
    pub expires_at: Option<Option<i64>>,
    /// Disable (`true`) or enable (`false`) the link. Disabling a link
    /// that is disabled already keeps the time it was first disabled.
    pub disabled: Option<bool>,
    /// Redirect only phones and tablets (`true`) or everyone (`false`).
    pub mobile_only: Option<bool>,
    /// The link's tags from now on, checked and without repeats; the ones
    /// the workspace does not have yet are created.
    pub tags: Option<&'a [String]>,
}

/// One version of a link: its state after a change (ADR 0009).
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct LinkVersion {
    /// 1 for the creation, then one more per change.
    pub version: i64,
    /// `created`, `updated`, `deleted` or `restored`.
    pub change_type: String,
    /// Unix seconds.
    pub changed_at: i64,
    /// Who changed it.
    pub changed_by: Option<i64>,
    /// Slug then.
    pub slug: String,
    /// Target then.
    pub target_url: String,
    /// Title then.
    pub title: String,
    /// Expiry then.
    pub expires_at: Option<i64>,
    /// When it was disabled, if it was then.
    pub disabled_at: Option<i64>,
    /// Whether only phones and tablets were redirected then.
    #[sqlx(try_from = "i64")]
    pub mobile_only: Flag,
    /// The names of its tags then, one per line, in name order; empty for
    /// none.
    pub tags: String,
}

/// The columns of a [`WorkspaceRow`] from `workspaces w` and its
/// `workspace_members m`, for `concat!`.
macro_rules! workspace_columns {
    () => {
        "SELECT w.id, w.kind, w.name, w.slug, m.role, w.created_at, w.description, w.logo_hash, \
         w.default_expiry_days, w.default_mobile_only, w.members_custom_slugs"
    };
}
pub(crate) use workspace_columns;

/// The columns of a [`Link`].
macro_rules! link_columns {
    () => {
        "id, workspace_id, slug, target_url, title, created_at, updated_at, created_by, \
         updated_by, deleted_at, deleted_by, expires_at, disabled_at, mobile_only, \
         (SELECT COALESCE(CAST(SUM(clicks) AS BIGINT), 0) FROM link_clicks \
         WHERE link_id = links.id) AS clicks, \
         (SELECT t.created_at FROM link_takedowns t WHERE t.link_id = links.id \
         AND t.deleted_at IS NULL) AS taken_down_at, \
         (SELECT t.reason FROM link_takedowns t WHERE t.link_id = links.id \
         AND t.deleted_at IS NULL) AS takedown_reason"
    };
}

/// A search as a `LIKE` pattern: lower-cased, its own `%`, `_` and `!`
/// escaped with `!`, and wrapped in `%`. No search matches everything.
pub(crate) fn like_pattern(search: Option<&str>) -> String {
    let search = search.map(str::trim).unwrap_or_default().to_lowercase();
    let mut pattern = String::from("%");
    for c in search.chars() {
        if matches!(c, '%' | '_' | '!') {
            pattern.push('!');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

impl Db {
    /// Creates the personal workspace of a user, with them as its owner,
    /// inside the transaction that creates them.
    pub(crate) async fn create_personal_workspace(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        user_id: i64,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO workspaces (kind, name, personal_user_id, created_at, updated_at, \
             created_by, updated_by) VALUES ('personal', 'Personal', $1, $2, $3, $4, $5)",
        ))
        .bind(user_id)
        .bind(change.at)
        .bind(change.at)
        .bind(change.by)
        .bind(change.by)
        .execute(&mut **tx)
        .await?;
        let id: i64 =
            sqlx::query_scalar(self.sql("SELECT id FROM workspaces WHERE personal_user_id = $1"))
                .bind(user_id)
                .fetch_one(&mut **tx)
                .await?;
        self.keep_workspace_version(tx, id, "created", change)
            .await?;
        self.add_member_in(tx, id, user_id, WorkspaceRole::Owner, change)
            .await
    }

    /// The live workspaces `user_id` belongs to, with their role: the
    /// personal one first, then organizations by name.
    pub async fn workspaces(&self, user_id: i64) -> Result<Vec<Workspace>, DbError> {
        sqlx::query_as::<_, WorkspaceRow>(self.sql(concat!(
            workspace_columns!(),
            " FROM workspaces w JOIN workspace_members m ON m.workspace_id = w.id \
             WHERE m.user_id = $1 AND m.deleted_at IS NULL AND w.deleted_at IS NULL \
             ORDER BY CASE WHEN w.kind = 'personal' THEN 0 ELSE 1 END, w.name, w.id",
        )))
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(Workspace::from).collect())
        .map_err(DbError::from)
    }

    /// `user_id`'s role in a live workspace; `None` when they are not a
    /// member or it does not exist.
    pub async fn workspace_role(
        &self,
        workspace_id: i64,
        user_id: i64,
    ) -> Result<Option<WorkspaceRole>, DbError> {
        sqlx::query_scalar::<_, String>(self.sql(
            "SELECT m.role FROM workspace_members m JOIN workspaces w ON w.id = m.workspace_id \
             WHERE m.workspace_id = $1 AND m.user_id = $2 AND m.deleted_at IS NULL \
             AND w.deleted_at IS NULL",
        ))
        .bind(workspace_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map(|role| role.as_deref().and_then(WorkspaceRole::parse))
        .map_err(DbError::from)
    }

    /// The link defaults of a live workspace; `None` when there is none. A
    /// personal workspace's are the column defaults, which never change:
    /// those of [`LinkDefaults::default`] (docs/adr/0025-link-defaults.md).
    pub async fn link_defaults(&self, workspace_id: i64) -> Result<Option<LinkDefaults>, DbError> {
        sqlx::query_as::<_, (Option<i64>, i64, i64)>(self.sql(
            "SELECT default_expiry_days, default_mobile_only, members_custom_slugs \
             FROM workspaces WHERE id = $1 AND deleted_at IS NULL",
        ))
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await
        .map(|row| {
            row.map(
                |(expiry_days, mobile_only, members_custom_slugs)| LinkDefaults {
                    expiry_days,
                    mobile_only: mobile_only != 0,
                    members_custom_slugs: members_custom_slugs != 0,
                },
            )
        })
        .map_err(DbError::from)
    }

    /// Creates a link; [`DbError::Conflict`] when a live link has the slug.
    pub async fn create_link(&self, new: &NewLink<'_>) -> Result<Link, DbError> {
        self.create_link_and_tags(new).await.map(|(link, _)| link)
    }

    /// [`Db::create_link`], with the IDs of the tags it created.
    pub async fn create_link_and_tags(
        &self,
        new: &NewLink<'_>,
    ) -> Result<(Link, Vec<i64>), DbError> {
        let created = async {
            let mut tx = self.pool.begin().await?;
            let (link, tags) = self.insert_link(&mut tx, new).await?;
            tx.commit().await.map(|()| (link, tags))
        };
        created.await.map_err(DbError::from)
    }

    /// Creates every link or none, in one transaction
    /// (docs/adr/0018-csv-import-export.md). When live links have some of
    /// the slugs, nothing is created and [`Imported::Taken`] names them;
    /// [`DbError::Conflict`] when one was taken while the links were being
    /// written.
    pub async fn import_links(&self, links: &[NewLink<'_>]) -> Result<Imported, DbError> {
        let imported = async {
            let mut tx = self.pool.begin().await?;
            let mut taken = Vec::new();
            for (index, new) in links.iter().enumerate() {
                let count: i64 = sqlx::query_scalar(
                    self.sql("SELECT COUNT(*) FROM links WHERE slug = $1 AND deleted_at IS NULL"),
                )
                .bind(new.slug)
                .fetch_one(&mut *tx)
                .await?;
                if count > 0 {
                    taken.push(index);
                }
            }
            if !taken.is_empty() {
                return Ok(Imported::Taken(taken));
            }
            let mut created = Vec::with_capacity(links.len());
            let mut tags = Vec::new();
            for new in links {
                let (link, new_tags) = self.insert_link(&mut tx, new).await?;
                created.push(link);
                tags.extend(new_tags);
            }
            tx.commit().await.map(|()| Imported::Created {
                links: created,
                tags,
            })
        };
        imported.await.map_err(DbError::from)
    }

    /// Every live link of a workspace, oldest first, for its export.
    pub async fn workspace_links(&self, workspace_id: i64) -> Result<Vec<Link>, DbError> {
        sqlx::query_as::<_, Link>(self.sql(concat!(
            "SELECT ",
            link_columns!(),
            " FROM links WHERE workspace_id = $1 AND deleted_at IS NULL ORDER BY id",
        )))
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Inserts a link, its tags and its first version in `tx`, with the IDs
    /// of the tags it created.
    async fn insert_link(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        new: &NewLink<'_>,
    ) -> Result<(Link, Vec<i64>), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO links (workspace_id, slug, target_url, title, created_at, updated_at, \
                 created_by, updated_by, expires_at, disabled_at, mobile_only) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        ))
        .bind(new.workspace_id)
        .bind(new.slug)
        .bind(new.target_url)
        .bind(new.title)
        .bind(new.change.at)
        .bind(new.change.at)
        .bind(new.change.by)
        .bind(new.change.by)
        .bind(new.expires_at)
        .bind(new.disabled_at)
        .bind(i64::from(new.mobile_only))
        .execute(&mut **tx)
        .await?;
        // Read back by the unique slug, as users are.
        let link = sqlx::query_as::<_, Link>(self.sql(concat!(
            "SELECT ",
            link_columns!(),
            " FROM links WHERE slug = $1 AND deleted_at IS NULL",
        )))
        .bind(new.slug)
        .fetch_one(&mut **tx)
        .await?;
        let mut tags = Vec::new();
        if !new.tags.is_empty() {
            tags = self
                .set_link_tags_in(tx, link.id, new.workspace_id, new.tags, &new.change)
                .await?;
        }
        self.keep_link_version(tx, link.id, "created", &new.change)
            .await
            .map(|()| (link, tags))
    }

    /// A link by ID, live or deleted.
    pub async fn link(&self, id: i64) -> Result<Option<Link>, DbError> {
        sqlx::query_as::<_, Link>(self.sql(concat!(
            "SELECT ",
            link_columns!(),
            " FROM links WHERE id = $1",
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The destination and state of the live link with this slug, when its
    /// workspace is live too: the public redirect, in one query. The caller
    /// decides from `taken_down_at`, `expires_at` and `disabled_at` whether
    /// to redirect.
    pub async fn link_target(&self, slug: &str) -> Result<Option<LinkTarget>, DbError> {
        sqlx::query_as(self.sql(
            "SELECT l.id, l.target_url, l.expires_at, l.disabled_at, l.mobile_only, l.title, \
             CASE WHEN w.kind = 'organization' THEN w.name END AS organization_name, (SELECT t.created_at FROM link_takedowns t \
             WHERE t.link_id = l.id AND t.deleted_at IS NULL) AS taken_down_at \
             FROM links l JOIN workspaces w ON w.id = l.workspace_id \
             WHERE l.slug = $1 AND l.deleted_at IS NULL AND w.deleted_at IS NULL",
        ))
        .bind(slug)
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// A page of a workspace's live links, newest first, matching `search`
    /// in the slug, target or title without regard to case, and having the
    /// tag named `tag` when one is given, and their total.
    pub async fn list_links(
        &self,
        workspace_id: i64,
        search: Option<&str>,
        tag: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Link>, i64), DbError> {
        let pattern = like_pattern(search);
        // Tag names are never empty, so an empty key means any tag.
        let tag_key = tag.map(str::trim).unwrap_or_default().to_lowercase();
        let rows = sqlx::query_as::<_, Link>(self.sql(concat!(
            "SELECT ",
            link_columns!(),
            " FROM links WHERE workspace_id = $1 AND deleted_at IS NULL \
             AND (LOWER(slug) LIKE $2 ESCAPE '!' OR LOWER(target_url) LIKE $3 ESCAPE '!' \
             OR LOWER(title) LIKE $4 ESCAPE '!') AND ($5 = '' OR id IN (\
             SELECT lt.link_id FROM link_tags lt JOIN tags t ON t.id = lt.tag_id \
             WHERE t.workspace_id = $6 AND t.name_key = $7 AND t.deleted_at IS NULL)) \
             ORDER BY id DESC LIMIT $8 OFFSET $9",
        )))
        .bind(workspace_id)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&tag_key)
        .bind(workspace_id)
        .bind(&tag_key)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await;
        let total = sqlx::query_scalar(self.sql(
            "SELECT COUNT(*) FROM links WHERE workspace_id = $1 AND deleted_at IS NULL \
             AND (LOWER(slug) LIKE $2 ESCAPE '!' OR LOWER(target_url) LIKE $3 ESCAPE '!' \
             OR LOWER(title) LIKE $4 ESCAPE '!') AND ($5 = '' OR id IN (\
             SELECT lt.link_id FROM link_tags lt JOIN tags t ON t.id = lt.tag_id \
             WHERE t.workspace_id = $6 AND t.name_key = $7 AND t.deleted_at IS NULL))",
        ))
        .bind(workspace_id)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&pattern)
        .bind(&tag_key)
        .bind(workspace_id)
        .bind(&tag_key)
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from);
        rows.map_err(DbError::from)
            .and_then(|rows| total.map(|total| (rows, total)))
    }

    /// A page of a workspace's deleted links, most recently deleted first,
    /// and their total.
    pub async fn list_deleted_links(
        &self,
        workspace_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Link>, i64), DbError> {
        let rows = sqlx::query_as::<_, Link>(self.sql(concat!(
            "SELECT ",
            link_columns!(),
            " FROM links WHERE workspace_id = $1 AND deleted_at IS NOT NULL \
             ORDER BY deleted_at DESC, id DESC LIMIT $2 OFFSET $3",
        )))
        .bind(workspace_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await;
        let total =
            sqlx::query_scalar(self.sql(
                "SELECT COUNT(*) FROM links WHERE workspace_id = $1 AND deleted_at IS NOT NULL",
            ))
            .bind(workspace_id)
            .fetch_one(&self.pool)
            .await
            .map_err(DbError::from);
        rows.map_err(DbError::from)
            .and_then(|rows| total.map(|total| (rows, total)))
    }

    /// Applies `patch` to a live link; `None` when there is none or a
    /// takedown is in force on it (docs/adr/0016-abuse-controls.md),
    /// [`DbError::Conflict`] when another live link has the new slug.
    pub async fn update_link(
        &self,
        id: i64,
        patch: &LinkPatch<'_>,
        change: &Change,
    ) -> Result<Option<Link>, DbError> {
        self.update_link_and_tags(id, patch, change)
            .await
            .map(|updated| updated.map(|(link, _)| link))
    }

    /// [`Db::update_link`], with the IDs of the tags it created.
    pub async fn update_link_and_tags(
        &self,
        id: i64,
        patch: &LinkPatch<'_>,
        change: &Change,
    ) -> Result<Option<(Link, Vec<i64>)>, DbError> {
        let updated = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE links SET slug = COALESCE($1, slug), target_url = COALESCE($2, target_url), \
                 title = COALESCE($3, title), \
                 expires_at = CASE WHEN $4 = 1 THEN $5 ELSE expires_at END, \
                 disabled_at = CASE WHEN $6 = 1 THEN COALESCE(disabled_at, $7) \
                 WHEN $8 = 1 THEN NULL ELSE disabled_at END, \
                 mobile_only = COALESCE($9, mobile_only), \
                 updated_at = $10, updated_by = $11 \
                 WHERE id = $12 AND deleted_at IS NULL AND NOT EXISTS (SELECT 1 FROM link_takedowns t \
                 WHERE t.link_id = links.id AND t.deleted_at IS NULL)",
            ))
            .bind(patch.slug)
            .bind(patch.target_url)
            .bind(patch.title)
            .bind(i64::from(patch.expires_at.is_some()))
            .bind(patch.expires_at.flatten())
            .bind(i64::from(patch.disabled == Some(true)))
            .bind(change.at)
            .bind(i64::from(patch.disabled == Some(false)))
            .bind(patch.mobile_only.map(i64::from))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            let updated = done.rows_affected() > 0;
            let mut created = Vec::new();
            if updated {
                if let Some(tags) = patch.tags {
                    let workspace_id: i64 = sqlx::query_scalar(
                        self.sql("SELECT workspace_id FROM links WHERE id = $1"),
                    )
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
                    created = self
                        .set_link_tags_in(&mut tx, id, workspace_id, tags, change)
                        .await?;
                }
                self.keep_link_version(&mut tx, id, "updated", change)
                    .await?;
            }
            tx.commit().await.map(|()| updated.then_some(created))
        };
        match updated.await.map_err(DbError::from) {
            Ok(Some(created)) => self
                .link(id)
                .await
                .map(|found| found.map(|link| (link, created))),
            Ok(None) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Deletes a live link softly; `false` when there is none or a takedown
    /// is in force on it.
    pub async fn delete_link(&self, id: i64, change: &Change) -> Result<bool, DbError> {
        let deleted = async {
            let mut tx = self.pool.begin().await?;
            self.keep_link_version(&mut tx, id, "deleted", change)
                .await?;
            let done = sqlx::query(self.sql(
                "UPDATE links SET deleted_at = $1, deleted_by = $2, deleted_id = id \
                 WHERE id = $3 AND deleted_at IS NULL AND NOT EXISTS (SELECT 1 FROM link_takedowns t \
                 WHERE t.link_id = links.id AND t.deleted_at IS NULL)",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            // Nothing deleted: the version kept above is undone too.
            if done.rows_affected() > 0 {
                tx.commit().await.map(|()| true)
            } else {
                tx.rollback().await.map(|()| false)
            }
        };
        deleted.await.map_err(DbError::from)
    }

    /// Restores a deleted link; `None` when there is no such deleted link or
    /// a takedown is in force on it,
    /// [`DbError::Conflict`] when a live link has taken its slug since.
    pub async fn restore_link(&self, id: i64, change: &Change) -> Result<Option<Link>, DbError> {
        let restored = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE links SET deleted_at = NULL, deleted_by = NULL, deleted_id = 0, \
                 updated_at = $1, updated_by = $2 WHERE id = $3 AND deleted_at IS NOT NULL \
                 AND NOT EXISTS (SELECT 1 FROM link_takedowns t WHERE t.link_id = links.id \
                 AND t.deleted_at IS NULL)",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            // A link that was not deleted is not restored, and gets no
            // version.
            let restored = done.rows_affected() > 0;
            if restored {
                self.keep_link_version(&mut tx, id, "restored", change)
                    .await?;
            }
            tx.commit().await.map(|()| restored)
        };
        match restored.await.map_err(DbError::from) {
            Ok(true) => self.link(id).await,
            Ok(false) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Every version of a link, deleted or not, oldest first.
    pub async fn link_history(&self, id: i64) -> Result<Vec<LinkVersion>, DbError> {
        sqlx::query_as::<_, LinkVersion>(self.sql(
            "SELECT version, change_type, changed_at, changed_by, slug, target_url, title, \
             expires_at, disabled_at, mobile_only, tags FROM links_history WHERE link_id = $1 \
             ORDER BY version",
        ))
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Keeps the live link's state after `change` as its next version.
    /// Inserts nothing when there is no such live link.
    async fn keep_link_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        let tags = self.link_tag_names_in(tx, id).await?.join("\n");
        sqlx::query(self.sql(
            "INSERT INTO links_history (link_id, version, change_type, changed_at, changed_by, \
             workspace_id, slug, target_url, title, \
             expires_at, disabled_at, mobile_only, tags) \
             SELECT id, (SELECT COALESCE(MAX(version), 0) + 1 FROM links_history WHERE link_id = $1), \
             $2, $3, $4, workspace_id, slug, target_url, title, expires_at, disabled_at, mobile_only, \
             $5 \
             FROM links \
             WHERE id = $6 AND deleted_at IS NULL",
        ))
        .bind(id)
        .bind(kind)
        .bind(change.at)
        .bind(change.by)
        .bind(tags)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map(drop)
    }
}

#[cfg(test)]
mod tests;
