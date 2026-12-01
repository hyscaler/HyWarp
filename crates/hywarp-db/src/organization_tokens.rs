// SPDX-License-Identifier: AGPL-3.0-or-later

//! API tokens that belong to an organization
//! (docs/adr/0026-organization-tokens.md).
//!
//! Nothing here checks who asks: callers check the user's
//! [`WorkspaceRole`] first. What the database guarantees is kept here: only
//! the SHA-256 of a token is stored, a revoked token stays revoked, and a
//! token answers only while its organization is live.

use crate::{Change, Db, DbError, WorkspaceRole};

/// An organization's token, as its Admins and Owners see it. The token
/// itself is shown once, when made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrganizationToken {
    /// Its ID.
    pub id: i64,
    /// The organization it acts in.
    pub workspace_id: i64,
    /// What it is for.
    pub name: String,
    /// The role it acts with: Admin, Member or Viewer.
    pub role: WorkspaceRole,
    /// Its first characters, to tell tokens apart.
    pub prefix: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Who made it.
    pub created_by: Option<i64>,
    /// Unix seconds of its last use, if any.
    pub last_used_at: Option<i64>,
    /// Unix seconds it stops working at, if ever.
    pub expires_at: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct TokenRow {
    id: i64,
    workspace_id: i64,
    name: String,
    role: String,
    prefix: String,
    created_at: i64,
    created_by: Option<i64>,
    last_used_at: Option<i64>,
    expires_at: Option<i64>,
}

impl From<TokenRow> for OrganizationToken {
    fn from(row: TokenRow) -> OrganizationToken {
        OrganizationToken {
            id: row.id,
            workspace_id: row.workspace_id,
            name: row.name,
            // The CHECK constraint allows nothing else.
            role: WorkspaceRole::parse(&row.role).unwrap_or(WorkspaceRole::Viewer),
            prefix: row.prefix,
            created_at: row.created_at,
            created_by: row.created_by,
            last_used_at: row.last_used_at,
            expires_at: row.expires_at,
        }
    }
}

/// What making an organization token needs, already checked.
#[derive(Clone, Copy, Debug)]
pub struct NewOrganizationToken<'a> {
    /// The organization it acts in.
    pub workspace_id: i64,
    /// What it is for.
    pub name: &'a str,
    /// Admin, Member or Viewer.
    pub role: WorkspaceRole,
    /// SHA-256 of the token.
    pub token_hash: &'a str,
    /// Its first characters.
    pub prefix: &'a str,
    /// Unix seconds it stops working at, if ever.
    pub expires_at: Option<i64>,
    /// When, and by whom.
    pub change: Change,
}

/// The columns of a [`TokenRow`], for `concat!`: tokens not revoked.
macro_rules! token_select {
    () => {
        "SELECT id, workspace_id, name, role, prefix, created_at, created_by, last_used_at, \
         expires_at FROM organization_tokens WHERE deleted_at IS NULL"
    };
}

impl Db {
    /// Makes a token and answers it as listed.
    pub async fn create_organization_token(
        &self,
        new: &NewOrganizationToken<'_>,
    ) -> Result<OrganizationToken, DbError> {
        let created = async {
            let mut tx = self.pool.begin().await?;
            sqlx::query(self.sql(
                "INSERT INTO organization_tokens (workspace_id, name, role, token_hash, prefix, \
                 expires_at, created_at, updated_at, created_by, updated_by) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            ))
            .bind(new.workspace_id)
            .bind(new.name)
            .bind(new.role.as_str())
            .bind(new.token_hash)
            .bind(new.prefix)
            .bind(new.expires_at)
            .bind(new.change.at)
            .bind(new.change.at)
            .bind(new.change.by)
            .bind(new.change.by)
            .execute(&mut *tx)
            .await?;
            let row = sqlx::query_as::<_, TokenRow>(
                self.sql(concat!(token_select!(), " AND token_hash = $1")),
            )
            .bind(new.token_hash)
            .fetch_one(&mut *tx)
            .await?;
            self.keep_token_version(&mut tx, row.id, "created", &new.change)
                .await?;
            tx.commit().await.map(|()| OrganizationToken::from(row))
        };
        created.await.map_err(DbError::from)
    }

    /// An organization's tokens not revoked, expired ones too, newest
    /// first.
    pub async fn organization_tokens(
        &self,
        workspace_id: i64,
    ) -> Result<Vec<OrganizationToken>, DbError> {
        sqlx::query_as::<_, TokenRow>(self.sql(concat!(
            token_select!(),
            " AND workspace_id = $1 ORDER BY id DESC"
        )))
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map(|rows| rows.into_iter().map(OrganizationToken::from).collect())
        .map_err(DbError::from)
    }

    /// Revokes a token of the organization for good, and answers it as it
    /// was; `None` when the organization has no such token not revoked.
    pub async fn revoke_organization_token(
        &self,
        workspace_id: i64,
        id: i64,
        change: &Change,
    ) -> Result<Option<OrganizationToken>, DbError> {
        let revoked = async {
            let mut tx = self.pool.begin().await?;
            let Some(row) = sqlx::query_as::<_, TokenRow>(self.sql(concat!(
                token_select!(),
                " AND id = $1 AND workspace_id = $2"
            )))
            .bind(id)
            .bind(workspace_id)
            .fetch_optional(&mut *tx)
            .await?
            else {
                return Ok(None);
            };
            self.keep_token_version(&mut tx, id, "revoked", change)
                .await?;
            sqlx::query(self.sql(
                "UPDATE organization_tokens SET deleted_at = $1, deleted_by = $2, deleted_id = id, \
                 updated_at = $3, updated_by = $4 WHERE id = $5",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tx.commit()
                .await
                .map(|()| Some(OrganizationToken::from(row)))
        };
        revoked.await.map_err(DbError::from)
    }

    /// The token with this hash that works at `now`: not revoked, not
    /// expired, and of a live organization.
    pub async fn organization_token(
        &self,
        token_hash: &str,
        now: i64,
    ) -> Result<Option<OrganizationToken>, DbError> {
        sqlx::query_as::<_, TokenRow>(self.sql(
            "SELECT t.id, t.workspace_id, t.name, t.role, t.prefix, t.created_at, t.created_by, \
             t.last_used_at, t.expires_at FROM organization_tokens t \
             JOIN workspaces w ON w.id = t.workspace_id \
             WHERE t.token_hash = $1 AND t.deleted_at IS NULL \
             AND (t.expires_at IS NULL OR t.expires_at > $2) \
             AND w.kind = 'organization' AND w.deleted_at IS NULL",
        ))
        .bind(token_hash)
        .bind(now)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(OrganizationToken::from))
        .map_err(DbError::from)
    }

    /// Records a token's use. Not a change to the record: no version.
    pub async fn touch_organization_token(&self, id: i64, now: i64) -> Result<(), DbError> {
        sqlx::query(self.sql("UPDATE organization_tokens SET last_used_at = $1 WHERE id = $2"))
            .bind(now)
            .bind(id)
            .execute(&self.pool)
            .await
            .map(drop)
            .map_err(DbError::from)
    }

    /// Keeps the token's state after `change` as its next version, never
    /// its hash. Inserts nothing when there is no such token not revoked.
    async fn keep_token_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO organization_tokens_history (token_id, version, change_type, changed_at, \
             changed_by, workspace_id, name, role, prefix, expires_at) \
             SELECT id, (SELECT COALESCE(MAX(version), 0) + 1 FROM organization_tokens_history \
             WHERE token_id = $1), $2, $3, $4, workspace_id, name, role, prefix, expires_at \
             FROM organization_tokens WHERE id = $5 AND deleted_at IS NULL",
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
