// SPDX-License-Identifier: AGPL-3.0-or-later

//! State that every server on one database must see, so several can serve
//! one installation behind a load balancer
//! (docs/adr/0024-several-instances.md): single sign-ons under way, the
//! shared rate limits, the version of the blocked hosts, and the lock that
//! keeps two first installs apart.
//!
//! These rows are short-lived, like sessions: they end by time or by use,
//! with no soft delete and no history.

use sqlx::Connection;

use crate::{Db, DbError, NewUser, User};

/// A single sign-on under way at the provider (ADR 0010), stored under the
/// SHA-256 of its state.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct SsoPending {
    /// The PKCE code verifier.
    pub verifier: String,
    /// The nonce the ID token must carry.
    pub nonce: String,
    /// The local path to land on.
    pub redirect: String,
    /// The provider's token endpoint, from its discovery document.
    pub token_endpoint: String,
    /// Unix seconds it ends at.
    pub expires_at: i64,
}

/// What [`Db::install`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    /// The database had no admin: this one was created.
    Created(User),
    /// Another install got there first: the database has an admin, and
    /// none was created.
    Joined,
}

impl Db {
    /// Stores a sign-on under way, under the hash of its state.
    pub async fn create_sso_pending(
        &self,
        state_hash: &str,
        pending: &SsoPending,
        now: i64,
    ) -> Result<(), DbError> {
        sqlx::query(self.sql(
            "INSERT INTO sso_pending (state_hash, verifier, nonce, redirect, token_endpoint, \
             created_at, expires_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        ))
        .bind(state_hash)
        .bind(&pending.verifier)
        .bind(&pending.nonce)
        .bind(&pending.redirect)
        .bind(&pending.token_endpoint)
        .bind(now)
        .bind(pending.expires_at)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(DbError::from)
    }

    /// Uses a sign-on under way, once: whoever deletes its row gets it, so
    /// two callbacks with one state, on one server or two, never both do.
    /// `None` when it is unknown, expired or already used.
    pub async fn take_sso_pending(
        &self,
        state_hash: &str,
        now: i64,
    ) -> Result<Option<SsoPending>, DbError> {
        let taken = async {
            let found = sqlx::query_as::<_, SsoPending>(self.sql(
                "SELECT verifier, nonce, redirect, token_endpoint, expires_at FROM sso_pending \
                 WHERE state_hash = $1 AND expires_at > $2",
            ))
            .bind(state_hash)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?;
            let Some(found) = found else {
                return Ok(None);
            };
            sqlx::query(self.sql("DELETE FROM sso_pending WHERE state_hash = $1"))
                .bind(state_hash)
                .execute(&self.pool)
                .await
                .map(|done| (done.rows_affected() == 1).then_some(found))
        };
        taken.await.map_err(DbError::from)
    }

    /// Deletes the sign-ons that ended by `now`.
    pub async fn delete_expired_sso_pending(&self, now: i64) -> Result<u64, DbError> {
        sqlx::query(self.sql("DELETE FROM sso_pending WHERE expires_at <= $1"))
            .bind(now)
            .execute(&self.pool)
            .await
            .map(|done| done.rows_affected())
            .map_err(DbError::from)
    }

    /// How many attempts the key with this hash made after `since`, and
    /// when the oldest of them was.
    pub async fn rate_attempts(
        &self,
        key_hash: &str,
        since: i64,
    ) -> Result<(i64, Option<i64>), DbError> {
        sqlx::query_as::<_, (i64, Option<i64>)>(
            self.sql(
                "SELECT COUNT(*), MIN(at) FROM rate_limit_events WHERE key_hash = $1 AND at > $2",
            ),
        )
        .bind(key_hash)
        .bind(since)
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Counts an attempt of the key with this hash at `at`.
    pub async fn record_rate_attempt(&self, key_hash: &str, at: i64) -> Result<(), DbError> {
        sqlx::query(self.sql("INSERT INTO rate_limit_events (key_hash, at) VALUES ($1, $2)"))
            .bind(key_hash)
            .bind(at)
            .execute(&self.pool)
            .await
            .map(drop)
            .map_err(DbError::from)
    }

    /// Forgets the attempts of the key with this hash, after a success.
    pub async fn clear_rate_attempts(&self, key_hash: &str) -> Result<(), DbError> {
        sqlx::query(self.sql("DELETE FROM rate_limit_events WHERE key_hash = $1"))
            .bind(key_hash)
            .execute(&self.pool)
            .await
            .map(drop)
            .map_err(DbError::from)
    }

    /// Deletes the attempts made at or before `before`, which no window
    /// counts any more.
    pub async fn delete_rate_attempts_before(&self, before: i64) -> Result<u64, DbError> {
        sqlx::query(self.sql("DELETE FROM rate_limit_events WHERE at <= $1"))
            .bind(before)
            .execute(&self.pool)
            .await
            .map(|done| done.rows_affected())
            .map_err(DbError::from)
    }

    /// The version of the blocked hosts: one more with every change.
    pub async fn blocklist_version(&self) -> Result<i64, DbError> {
        sqlx::query_scalar(self.sql("SELECT version FROM blocklist_version WHERE id = 1"))
            .fetch_one(&self.pool)
            .await
            .map_err(DbError::from)
    }

    /// Counts a change to the blocked hosts, inside its write. On
    /// PostgreSQL the row stays locked until the write commits, so the
    /// versions that other servers read only ever go up.
    pub(crate) async fn bump_blocklist_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql("UPDATE blocklist_version SET version = version + 1 WHERE id = 1"))
            .execute(&mut **tx)
            .await
            .map(drop)
    }

    /// Creates `admin` unless the database has an admin already; migrate
    /// first. On PostgreSQL this runs under an advisory lock, so of two
    /// servers installing on one empty database at once, the second waits
    /// and then finds the first one's admin: [`Installed::Joined`]. SQLite
    /// serves one server, which needs no lock.
    pub async fn install(&self, admin: &NewUser<'_>) -> Result<Installed, DbError> {
        let lock = match self.backend.install_lock() {
            Some(statement) => Some(self.lock(statement).await?),
            None => None,
        };
        let installed = self.first_admin(admin).await;
        // Closing the connection ends its session, and the lock with it,
        // also when the install failed.
        if let Some(lock) = lock {
            let _ = lock.close().await;
        }
        installed
    }

    /// A connection of its own, outside the pool, holding the lock that
    /// `statement` takes.
    async fn lock(&self, statement: &'static str) -> Result<sqlx::AnyConnection, DbError> {
        let locked = async {
            let mut conn = self.pool.acquire().await?.detach();
            sqlx::query(statement)
                .bind(crate::INSTALL_LOCK)
                .execute(&mut conn)
                .await
                .map(|_| conn)
        };
        locked.await.map_err(DbError::from)
    }

    async fn first_admin(&self, admin: &NewUser<'_>) -> Result<Installed, DbError> {
        if self.count_active_admins().await? > 0 {
            return Ok(Installed::Joined);
        }
        self.create_user(admin).await.map(Installed::Created)
    }
}

#[cfg(test)]
mod tests;
