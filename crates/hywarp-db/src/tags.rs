// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tags of a workspace and the tags of its links (docs/adr/0017-tags.md).
//!
//! A tag is a record like a link: made and changed by someone, deleted
//! softly, and kept in `tags_history`. A link's tag set is kept in
//! `link_tags`, and every version of the link keeps the names it had.
//! Callers check the user's role in the workspace first.

use std::collections::HashMap;

use crate::links::like_pattern;
use crate::{Change, Db, DbError};

/// A tag, live or deleted.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Tag {
    /// Its ID.
    pub id: i64,
    /// The workspace it belongs to.
    pub workspace_id: i64,
    /// Its name, in the case it was written.
    pub name: String,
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
    /// How many live links have it.
    pub links: i64,
}

/// One version of a tag: its state after a change (ADR 0009).
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct TagVersion {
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
}

/// The columns of a [`Tag`].
macro_rules! tag_columns {
    () => {
        "id, workspace_id, name, created_at, updated_at, created_by, updated_by, \
         deleted_at, deleted_by, \
         (SELECT COUNT(*) FROM link_tags lt JOIN links l ON l.id = lt.link_id \
         WHERE lt.tag_id = tags.id AND l.deleted_at IS NULL) AS links"
    };
}

/// The names of a link's live tags, by name.
const LINK_TAG_NAMES: &str = "SELECT t.name FROM link_tags lt JOIN tags t ON t.id = lt.tag_id \
     WHERE lt.link_id = $1 AND t.deleted_at IS NULL ORDER BY t.name_key, t.id";

/// The ID of the live tag of a workspace with a name key.
const LIVE_TAG_ID: &str =
    "SELECT id FROM tags WHERE workspace_id = $1 AND name_key = $2 AND deleted_at IS NULL";

/// What tags are unique by: the name lower-cased (the same rule as
/// `hywarp_links::tag_key`).
fn key_of(name: &str) -> String {
    name.to_lowercase()
}

/// Rows of `(link ID, tag name)` as the names of each link, in row order.
fn group(rows: Vec<(i64, String)>) -> HashMap<i64, Vec<String>> {
    let mut names: HashMap<i64, Vec<String>> = HashMap::new();
    for (link_id, name) in rows {
        names.entry(link_id).or_default().push(name);
    }
    names
}

impl Db {
    /// A tag by ID, live or deleted.
    pub async fn tag(&self, id: i64) -> Result<Option<Tag>, DbError> {
        sqlx::query_as::<_, Tag>(self.sql(concat!(
            "SELECT ",
            tag_columns!(),
            " FROM tags WHERE id = $1",
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The live tag of a workspace with this name, without regard to case.
    pub async fn live_tag_named(
        &self,
        workspace_id: i64,
        name: &str,
    ) -> Result<Option<Tag>, DbError> {
        sqlx::query_as::<_, Tag>(self.sql(concat!(
            "SELECT ",
            tag_columns!(),
            " FROM tags WHERE workspace_id = $1 AND name_key = $2 AND deleted_at IS NULL",
        )))
        .bind(workspace_id)
        .bind(key_of(name))
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// A workspace's live tags, by name.
    pub async fn list_tags(&self, workspace_id: i64) -> Result<Vec<Tag>, DbError> {
        sqlx::query_as::<_, Tag>(self.sql(concat!(
            "SELECT ",
            tag_columns!(),
            " FROM tags WHERE workspace_id = $1 AND deleted_at IS NULL \
             ORDER BY name_key, id",
        )))
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// A workspace's deleted tags, most recently deleted first.
    pub async fn list_deleted_tags(&self, workspace_id: i64) -> Result<Vec<Tag>, DbError> {
        sqlx::query_as::<_, Tag>(self.sql(concat!(
            "SELECT ",
            tag_columns!(),
            " FROM tags WHERE workspace_id = $1 AND deleted_at IS NOT NULL \
             ORDER BY deleted_at DESC, id DESC",
        )))
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Creates a tag; [`DbError::Conflict`] when a live tag of the
    /// workspace has the name.
    pub async fn create_tag(
        &self,
        workspace_id: i64,
        name: &str,
        change: &Change,
    ) -> Result<Tag, DbError> {
        let created = async {
            let mut tx = self.pool.begin().await?;
            let id = self
                .insert_tag_in(&mut tx, workspace_id, name, change)
                .await?;
            let tag = sqlx::query_as::<_, Tag>(self.sql(concat!(
                "SELECT ",
                tag_columns!(),
                " FROM tags WHERE id = $1",
            )))
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            tx.commit().await.map(|()| tag)
        };
        created.await.map_err(DbError::from)
    }

    /// Renames a live tag; `None` when there is none,
    /// [`DbError::Conflict`] when another live tag has the name.
    pub async fn rename_tag(
        &self,
        id: i64,
        name: &str,
        change: &Change,
    ) -> Result<Option<Tag>, DbError> {
        let renamed = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE tags SET name = $1, name_key = $2, updated_at = $3, updated_by = $4 \
                 WHERE id = $5 AND deleted_at IS NULL",
            ))
            .bind(name)
            .bind(key_of(name))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            self.keep_tag_version(&mut tx, id, "updated", change)
                .await?;
            tx.commit().await.map(|()| done.rows_affected() > 0)
        };
        match renamed.await.map_err(DbError::from) {
            Ok(true) => self.tag(id).await,
            Ok(false) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Deletes a live tag softly: its links lose it from their tags, and
    /// have it again if it is restored. `false` when there is none.
    pub async fn delete_tag(&self, id: i64, change: &Change) -> Result<bool, DbError> {
        let deleted = async {
            let mut tx = self.pool.begin().await?;
            self.keep_tag_version(&mut tx, id, "deleted", change)
                .await?;
            let done = sqlx::query(self.sql(
                "UPDATE tags SET deleted_at = $1, deleted_by = $2, deleted_id = id \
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

    /// Restores a deleted tag; `None` when there is no such deleted tag,
    /// [`DbError::Conflict`] when a live tag has taken its name since.
    pub async fn restore_tag(&self, id: i64, change: &Change) -> Result<Option<Tag>, DbError> {
        let restored = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE tags SET deleted_at = NULL, deleted_by = NULL, deleted_id = 0, \
                 updated_at = $1, updated_by = $2 WHERE id = $3 AND deleted_at IS NOT NULL",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            // A tag that was not deleted is not restored, and gets no
            // version.
            let restored = done.rows_affected() > 0;
            if restored {
                self.keep_tag_version(&mut tx, id, "restored", change)
                    .await?;
            }
            tx.commit().await.map(|()| restored)
        };
        match restored.await.map_err(DbError::from) {
            Ok(true) => self.tag(id).await,
            Ok(false) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Every version of a tag, deleted or not, oldest first.
    pub async fn tag_history(&self, id: i64) -> Result<Vec<TagVersion>, DbError> {
        sqlx::query_as::<_, TagVersion>(self.sql(
            "SELECT version, change_type, changed_at, changed_by, name FROM tags_history \
             WHERE tag_id = $1 ORDER BY version",
        ))
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The names of a link's live tags, by name.
    pub async fn link_tag_names(&self, link_id: i64) -> Result<Vec<String>, DbError> {
        sqlx::query_scalar::<_, String>(self.sql(LINK_TAG_NAMES))
            .bind(link_id)
            .fetch_all(&self.pool)
            .await
            .map_err(DbError::from)
    }

    /// The tag names of every link on the page [`Db::list_links`] answers
    /// for the same arguments, in one query, by link ID. Links without
    /// tags are missing from the map.
    pub async fn page_tag_names(
        &self,
        workspace_id: i64,
        search: Option<&str>,
        tag: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<HashMap<i64, Vec<String>>, DbError> {
        let pattern = like_pattern(search);
        let tag_key = tag.map(str::trim).unwrap_or_default().to_lowercase();
        let rows = sqlx::query_as::<_, (i64, String)>(self.sql(
            "SELECT lt.link_id, t.name FROM link_tags lt JOIN tags t ON t.id = lt.tag_id \
             WHERE t.deleted_at IS NULL AND lt.link_id IN (SELECT id FROM links \
             WHERE workspace_id = $1 AND deleted_at IS NULL \
             AND (LOWER(slug) LIKE $2 ESCAPE '!' OR LOWER(target_url) LIKE $3 ESCAPE '!' \
             OR LOWER(title) LIKE $4 ESCAPE '!') AND ($5 = '' OR id IN (\
             SELECT lt2.link_id FROM link_tags lt2 JOIN tags t2 ON t2.id = lt2.tag_id \
             WHERE t2.workspace_id = $6 AND t2.name_key = $7 AND t2.deleted_at IS NULL)) \
             ORDER BY id DESC LIMIT $8 OFFSET $9) ORDER BY lt.link_id, t.name_key, t.id",
        ))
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
        .await?;
        Ok(group(rows))
    }

    /// The tag names of every link on the page [`Db::list_deleted_links`]
    /// answers for the same arguments, in one query, by link ID.
    pub async fn deleted_page_tag_names(
        &self,
        workspace_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<HashMap<i64, Vec<String>>, DbError> {
        let rows = sqlx::query_as::<_, (i64, String)>(self.sql(
            "SELECT lt.link_id, t.name FROM link_tags lt JOIN tags t ON t.id = lt.tag_id \
             WHERE t.deleted_at IS NULL AND lt.link_id IN (SELECT id FROM links \
             WHERE workspace_id = $1 AND deleted_at IS NOT NULL \
             ORDER BY deleted_at DESC, id DESC LIMIT $2 OFFSET $3) \
             ORDER BY lt.link_id, t.name_key, t.id",
        ))
        .bind(workspace_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await?;
        Ok(group(rows))
    }

    /// The names of a link's live tags, by name, inside a transaction.
    pub(crate) async fn link_tag_names_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        link_id: i64,
    ) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar::<_, String>(self.sql(LINK_TAG_NAMES))
            .bind(link_id)
            .fetch_all(&mut **tx)
            .await
    }

    /// Makes `names` the tags of a link, creating the ones the workspace
    /// does not have yet. `names` are checked and have no repeats.
    pub(crate) async fn set_link_tags_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        link_id: i64,
        workspace_id: i64,
        names: &[String],
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        let mut ids = Vec::with_capacity(names.len());
        for name in names {
            let found = sqlx::query_scalar::<_, i64>(self.sql(LIVE_TAG_ID))
                .bind(workspace_id)
                .bind(key_of(name))
                .fetch_optional(&mut **tx)
                .await?;
            ids.push(match found {
                Some(id) => id,
                None => self.insert_tag_in(tx, workspace_id, name, change).await?,
            });
        }
        sqlx::query(self.sql("DELETE FROM link_tags WHERE link_id = $1"))
            .bind(link_id)
            .execute(&mut **tx)
            .await?;
        for id in ids {
            sqlx::query(self.sql(
                "INSERT INTO link_tags (link_id, tag_id, created_at, created_by) \
                 VALUES ($1, $2, $3, $4)",
            ))
            .bind(link_id)
            .bind(id)
            .bind(change.at)
            .bind(change.by)
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    /// Inserts a tag and its first version; the new tag's ID.
    async fn insert_tag_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        workspace_id: i64,
        name: &str,
        change: &Change,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO tags (workspace_id, name, name_key, created_at, updated_at, \
             created_by, updated_by) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        ))
        .bind(workspace_id)
        .bind(name)
        .bind(key_of(name))
        .bind(change.at)
        .bind(change.at)
        .bind(change.by)
        .bind(change.by)
        .execute(&mut **tx)
        .await?;
        let id: i64 = sqlx::query_scalar(self.sql(LIVE_TAG_ID))
            .bind(workspace_id)
            .bind(key_of(name))
            .fetch_one(&mut **tx)
            .await?;
        self.keep_tag_version(tx, id, "created", change).await?;
        Ok(id)
    }

    /// Keeps the live tag's state after `change` as its next version.
    /// Inserts nothing when there is no such live tag.
    async fn keep_tag_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(
            "INSERT INTO tags_history (tag_id, version, change_type, changed_at, changed_by, \
             workspace_id, name) \
             SELECT id, (SELECT COALESCE(MAX(version), 0) + 1 FROM tags_history WHERE tag_id = $1), \
             $2, $3, $4, workspace_id, name FROM tags WHERE id = $5 AND deleted_at IS NULL",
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
