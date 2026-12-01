// SPDX-License-Identifier: AGPL-3.0-or-later

//! Abuse controls for site admins (docs/adr/0016-abuse-controls.md): blocked
//! target hosts and link takedowns.
//!
//! A takedown names one link and shows only its slug, target and
//! workspace name; nothing here lists a workspace's links.

use crate::{Change, Db, DbError};

/// A blocked host pattern, live or deleted.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct BlockedHost {
    /// Its ID.
    pub id: i64,
    /// The host it blocks, with every subdomain.
    pub pattern: String,
    /// Why, for other admins; may be empty.
    pub reason: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds of the last change.
    pub updated_at: i64,
    /// Who added it.
    pub created_by: Option<i64>,
    /// Who changed it last.
    pub updated_by: Option<i64>,
    /// Unix seconds it was removed at; `None` while in force.
    pub deleted_at: Option<i64>,
    /// Who removed it.
    pub deleted_by: Option<i64>,
}

/// One version of a blocked host: its state after a change (ADR 0009).
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct BlockedHostVersion {
    /// 1 for the creation, then one more per change.
    pub version: i64,
    /// `created`, `deleted` or `restored`.
    pub change_type: String,
    /// Unix seconds.
    pub changed_at: i64,
    /// Who changed it.
    pub changed_by: Option<i64>,
    /// Pattern then.
    pub pattern: String,
    /// Reason then.
    pub reason: String,
}

/// A takedown of one link, in force or lifted.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Takedown {
    /// Its ID.
    pub id: i64,
    /// The link taken down.
    pub link_id: i64,
    /// The link's slug when it was taken down.
    pub slug: String,
    /// The link's target when it was taken down.
    pub target_url: String,
    /// The name of the link's workspace.
    pub workspace_name: String,
    /// Why, shown to the link's creator and its workspace's admins.
    pub reason: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds of the last change.
    pub updated_at: i64,
    /// Who took the link down.
    pub created_by: Option<i64>,
    /// Who changed it last.
    pub updated_by: Option<i64>,
    /// Unix seconds it was lifted at; `None` while in force.
    pub deleted_at: Option<i64>,
    /// Who lifted it.
    pub deleted_by: Option<i64>,
}

/// One version of a takedown (ADR 0009).
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct TakedownVersion {
    /// 1 for the creation, then one more per change.
    pub version: i64,
    /// `created`, `lifted` or `restored`.
    pub change_type: String,
    /// Unix seconds.
    pub changed_at: i64,
    /// Who changed it.
    pub changed_by: Option<i64>,
    /// The link.
    pub link_id: i64,
    /// Its slug then.
    pub slug: String,
    /// Its target then.
    pub target_url: String,
    /// Reason then.
    pub reason: String,
}

/// The columns of a [`BlockedHost`].
macro_rules! blocked_host_columns {
    () => {
        "id, pattern, reason, created_at, updated_at, created_by, updated_by, deleted_at, \
         deleted_by FROM blocked_hosts"
    };
}

/// The columns of a [`Takedown`], and the tables they come from.
macro_rules! takedown_columns {
    () => {
        "t.id, t.link_id, t.slug, t.target_url, w.name AS workspace_name, t.reason, \
         t.created_at, t.updated_at, t.created_by, t.updated_by, t.deleted_at, t.deleted_by \
         FROM link_takedowns t JOIN links l ON l.id = t.link_id \
         JOIN workspaces w ON w.id = l.workspace_id"
    };
}

impl Db {
    /// The blocked hosts in force, by pattern.
    pub async fn blocked_hosts(&self) -> Result<Vec<BlockedHost>, DbError> {
        sqlx::query_as::<_, BlockedHost>(self.sql(concat!(
            "SELECT ",
            blocked_host_columns!(),
            " WHERE deleted_at IS NULL ORDER BY pattern",
        )))
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The removed blocked hosts, most recently removed first.
    pub async fn deleted_blocked_hosts(&self) -> Result<Vec<BlockedHost>, DbError> {
        sqlx::query_as::<_, BlockedHost>(self.sql(concat!(
            "SELECT ",
            blocked_host_columns!(),
            " WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC",
        )))
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// A blocked host by ID, in force or removed.
    async fn blocked_host(&self, id: i64) -> Result<Option<BlockedHost>, DbError> {
        sqlx::query_as::<_, BlockedHost>(self.sql(concat!(
            "SELECT ",
            blocked_host_columns!(),
            " WHERE id = $1",
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Blocks `pattern`, already checked; [`DbError::Conflict`] when it is
    /// blocked already.
    pub async fn create_blocked_host(
        &self,
        pattern: &str,
        reason: &str,
        change: &Change,
    ) -> Result<BlockedHost, DbError> {
        let created = async {
            let mut tx = self.pool.begin().await?;
            sqlx::query(self.sql(
                "INSERT INTO blocked_hosts (pattern, reason, created_at, updated_at, created_by, \
                 updated_by) VALUES ($1, $2, $3, $4, $5, $6)",
            ))
            .bind(pattern)
            .bind(reason)
            .bind(change.at)
            .bind(change.at)
            .bind(change.by)
            .bind(change.by)
            .execute(&mut *tx)
            .await?;
            let host = sqlx::query_as::<_, BlockedHost>(self.sql(concat!(
                "SELECT ",
                blocked_host_columns!(),
                " WHERE pattern = $1 AND deleted_at IS NULL",
            )))
            .bind(pattern)
            .fetch_one(&mut *tx)
            .await?;
            self.keep_blocked_host_version(&mut tx, host.id, "created", change)
                .await?;
            tx.commit().await.map(|()| host)
        };
        created.await.map_err(DbError::from)
    }

    /// Removes a blocked host softly; `false` when none is in force.
    pub async fn delete_blocked_host(&self, id: i64, change: &Change) -> Result<bool, DbError> {
        let deleted = async {
            let mut tx = self.pool.begin().await?;
            self.keep_blocked_host_version(&mut tx, id, "deleted", change)
                .await?;
            let done = sqlx::query(self.sql(
                "UPDATE blocked_hosts SET deleted_at = $1, deleted_by = $2, deleted_id = id \
                 WHERE id = $3 AND deleted_at IS NULL",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await.map(|()| done.rows_affected() > 0)
        };
        deleted.await.map_err(DbError::from)
    }

    /// Puts a removed blocked host back in force; `None` when there is no
    /// such removed one, [`DbError::Conflict`] when its pattern is blocked
    /// again since.
    pub async fn restore_blocked_host(
        &self,
        id: i64,
        change: &Change,
    ) -> Result<Option<BlockedHost>, DbError> {
        let restored = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE blocked_hosts SET deleted_at = NULL, deleted_by = NULL, deleted_id = 0, \
                 updated_at = $1, updated_by = $2 WHERE id = $3 AND deleted_at IS NOT NULL",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            let restored = done.rows_affected() > 0;
            if restored {
                self.keep_blocked_host_version(&mut tx, id, "restored", change)
                    .await?;
            }
            tx.commit().await.map(|()| restored)
        };
        match restored.await.map_err(DbError::from) {
            Ok(true) => self.blocked_host(id).await,
            Ok(false) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Every version of a blocked host, oldest first.
    pub async fn blocked_host_history(&self, id: i64) -> Result<Vec<BlockedHostVersion>, DbError> {
        sqlx::query_as::<_, BlockedHostVersion>(self.sql(
            "SELECT version, change_type, changed_at, changed_by, pattern, reason \
             FROM blocked_hosts_history WHERE blocked_host_id = $1 ORDER BY version",
        ))
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Keeps the blocked host's state after `change` as its next version,
    /// when it is in force, and counts the change in the blocklist's
    /// version, so every server reloads its copy (ADR 0024).
    async fn keep_blocked_host_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO blocked_hosts_history (blocked_host_id, version, change_type, \
             changed_at, changed_by, pattern, reason) \
             SELECT id, (SELECT COALESCE(MAX(version), 0) + 1 FROM blocked_hosts_history \
             WHERE blocked_host_id = $1), $2, $3, $4, pattern, reason FROM blocked_hosts \
             WHERE id = $5 AND deleted_at IS NULL",
        ))
        .bind(id)
        .bind(kind)
        .bind(change.at)
        .bind(change.by)
        .bind(id)
        .execute(&mut **tx)
        .await?;
        self.bump_blocklist_version(tx).await
    }

    /// The takedowns in force, newest first.
    pub async fn takedowns(&self) -> Result<Vec<Takedown>, DbError> {
        sqlx::query_as::<_, Takedown>(self.sql(concat!(
            "SELECT ",
            takedown_columns!(),
            " WHERE t.deleted_at IS NULL ORDER BY t.created_at DESC, t.id DESC",
        )))
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The lifted takedowns, most recently lifted first.
    pub async fn lifted_takedowns(&self) -> Result<Vec<Takedown>, DbError> {
        sqlx::query_as::<_, Takedown>(self.sql(concat!(
            "SELECT ",
            takedown_columns!(),
            " WHERE t.deleted_at IS NOT NULL ORDER BY t.deleted_at DESC, t.id DESC",
        )))
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// A takedown by ID, in force or lifted.
    async fn takedown(&self, id: i64) -> Result<Option<Takedown>, DbError> {
        sqlx::query_as::<_, Takedown>(self.sql(concat!(
            "SELECT ",
            takedown_columns!(),
            " WHERE t.id = $1",
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Takes down the live link with `slug` in any live workspace; `None`
    /// when there is no such link, [`DbError::Conflict`] when it is taken
    /// down already.
    pub async fn create_takedown(
        &self,
        slug: &str,
        reason: &str,
        change: &Change,
    ) -> Result<Option<Takedown>, DbError> {
        let created = async {
            let mut tx = self.pool.begin().await?;
            sqlx::query(self.sql(
                "INSERT INTO link_takedowns (link_id, slug, target_url, reason, created_at, \
                 updated_at, created_by, updated_by) \
                 SELECT l.id, l.slug, l.target_url, $1, $2, $3, $4, $5 FROM links l \
                 JOIN workspaces w ON w.id = l.workspace_id \
                 WHERE l.slug = $6 AND l.deleted_at IS NULL AND w.deleted_at IS NULL",
            ))
            .bind(reason)
            .bind(change.at)
            .bind(change.at)
            .bind(change.by)
            .bind(change.by)
            .bind(slug)
            .execute(&mut *tx)
            .await?;
            let takedown = sqlx::query_as::<_, Takedown>(self.sql(concat!(
                "SELECT ",
                takedown_columns!(),
                " WHERE l.slug = $1 AND l.deleted_at IS NULL AND w.deleted_at IS NULL \
                 AND t.deleted_at IS NULL",
            )))
            .bind(slug)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(takedown) = &takedown {
                self.keep_takedown_version(&mut tx, takedown.id, "created", change)
                    .await?;
            }
            tx.commit().await.map(|()| takedown)
        };
        created.await.map_err(DbError::from)
    }

    /// Lifts a takedown in force; `false` when there is none.
    pub async fn lift_takedown(&self, id: i64, change: &Change) -> Result<bool, DbError> {
        let lifted = async {
            let mut tx = self.pool.begin().await?;
            self.keep_takedown_version(&mut tx, id, "lifted", change)
                .await?;
            let done = sqlx::query(self.sql(
                "UPDATE link_takedowns SET deleted_at = $1, deleted_by = $2, deleted_id = id \
                 WHERE id = $3 AND deleted_at IS NULL",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await.map(|()| done.rows_affected() > 0)
        };
        lifted.await.map_err(DbError::from)
    }

    /// Puts a lifted takedown back in force; `None` when there is no such
    /// lifted one, [`DbError::Conflict`] when its link is taken down again
    /// since.
    pub async fn restore_takedown(
        &self,
        id: i64,
        change: &Change,
    ) -> Result<Option<Takedown>, DbError> {
        let restored = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE link_takedowns SET deleted_at = NULL, deleted_by = NULL, deleted_id = 0, \
                 updated_at = $1, updated_by = $2 WHERE id = $3 AND deleted_at IS NOT NULL",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            let restored = done.rows_affected() > 0;
            if restored {
                self.keep_takedown_version(&mut tx, id, "restored", change)
                    .await?;
            }
            tx.commit().await.map(|()| restored)
        };
        match restored.await.map_err(DbError::from) {
            Ok(true) => self.takedown(id).await,
            Ok(false) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Every version of a takedown, oldest first.
    pub async fn takedown_history(&self, id: i64) -> Result<Vec<TakedownVersion>, DbError> {
        sqlx::query_as::<_, TakedownVersion>(self.sql(
            "SELECT version, change_type, changed_at, changed_by, link_id, slug, target_url, \
             reason FROM link_takedowns_history WHERE takedown_id = $1 ORDER BY version",
        ))
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Keeps the takedown's state after `change` as its next version, when
    /// it is in force.
    async fn keep_takedown_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO link_takedowns_history (takedown_id, version, change_type, changed_at, \
             changed_by, link_id, slug, target_url, reason) \
             SELECT id, (SELECT COALESCE(MAX(version), 0) + 1 FROM link_takedowns_history \
             WHERE takedown_id = $1), $2, $3, $4, link_id, slug, target_url, reason \
             FROM link_takedowns WHERE id = $5 AND deleted_at IS NULL",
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
