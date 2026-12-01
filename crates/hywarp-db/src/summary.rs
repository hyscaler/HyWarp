// SPDX-License-Identifier: AGPL-3.0-or-later

//! A workspace's figures for its dashboard: the clicks of all its links
//! together, its links with the most clicks, and with detailed analytics
//! its visitors. Read only, from the counters of [`crate::Click`] and the
//! rows of [`crate::NewVisit`].

use crate::{DayClicks, Db, DbError, Share};

/// A live link of a workspace and its clicks in a range of days.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct TopLink {
    /// The link.
    pub id: i64,
    /// Its slug.
    pub slug: String,
    /// Its title; empty when it has none.
    pub title: String,
    /// Its clicks in the range, programs included.
    pub clicks: i64,
}

impl Db {
    /// How many live links a workspace has.
    pub async fn count_links(&self, workspace_id: i64) -> Result<i64, DbError> {
        sqlx::query_scalar(
            self.sql("SELECT COUNT(*) FROM links WHERE workspace_id = $1 AND deleted_at IS NULL"),
        )
        .bind(workspace_id)
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The clicks of every link of a workspace, deleted ones included, on
    /// each day from `from_day` to `to_day`, both included, oldest first;
    /// days without clicks are left out.
    pub async fn workspace_clicks_per_day(
        &self,
        workspace_id: i64,
        from_day: i64,
        to_day: i64,
    ) -> Result<Vec<DayClicks>, DbError> {
        sqlx::query_as::<_, DayClicks>(self.sql(
            "SELECT c.day AS day, CAST(SUM(c.clicks) AS BIGINT) AS clicks, \
             CAST(SUM(CASE WHEN c.bot = 1 THEN c.clicks ELSE 0 END) AS BIGINT) AS bots \
             FROM link_clicks c JOIN links l ON l.id = c.link_id \
             WHERE l.workspace_id = $1 AND c.day >= $2 AND c.day <= $3 \
             GROUP BY c.day ORDER BY c.day",
        ))
        .bind(workspace_id)
        .bind(from_day)
        .bind(to_day)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The `limit` live links of a workspace with the most clicks from
    /// `from_day` to `to_day`, both included, most first and the newest
    /// link first on a tie; links without clicks in the range are left out.
    pub async fn workspace_top_links(
        &self,
        workspace_id: i64,
        from_day: i64,
        to_day: i64,
        limit: i64,
    ) -> Result<Vec<TopLink>, DbError> {
        sqlx::query_as::<_, TopLink>(self.sql(
            "SELECT l.id AS id, l.slug AS slug, l.title AS title, \
             CAST(SUM(c.clicks) AS BIGINT) AS clicks \
             FROM link_clicks c JOIN links l ON l.id = c.link_id \
             WHERE l.workspace_id = $1 AND l.deleted_at IS NULL \
             AND c.day >= $2 AND c.day <= $3 \
             GROUP BY l.id, l.slug, l.title ORDER BY SUM(c.clicks) DESC, l.id DESC LIMIT $4",
        ))
        .bind(workspace_id)
        .bind(from_day)
        .bind(to_day)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// People's clicks on the links of a workspace from `from_day` to
    /// `to_day` per country, for a map: every country, most clicks first;
    /// clicks without a known country are left out.
    pub async fn workspace_countries(
        &self,
        workspace_id: i64,
        from_day: i64,
        to_day: i64,
    ) -> Result<Vec<Share>, DbError> {
        sqlx::query_as::<_, Share>(self.sql(
            "SELECT v.country AS name, COUNT(*) AS clicks FROM link_visits v \
             JOIN links l ON l.id = v.link_id WHERE l.workspace_id = $1 \
             AND v.day >= $2 AND v.day <= $3 AND v.bot = 0 AND v.country <> '' \
             GROUP BY v.country ORDER BY COUNT(*) DESC, v.country",
        ))
        .bind(workspace_id)
        .bind(from_day)
        .bind(to_day)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// How many visitors clicked any link of a workspace from `from_day` to
    /// `to_day`, each counted once a day, as [`Db::visitors`] counts them
    /// for one link.
    pub async fn workspace_visitors(
        &self,
        workspace_id: i64,
        from_day: i64,
        to_day: i64,
    ) -> Result<i64, DbError> {
        sqlx::query_scalar(self.sql(
            "SELECT COUNT(*) FROM (SELECT DISTINCT v.day, v.visitor, \
             CASE WHEN v.visitor = '' THEN v.ip ELSE '' END AS ip, \
             CASE WHEN v.visitor = '' THEN v.user_agent ELSE '' END AS user_agent \
             FROM link_visits v \
             JOIN links l ON l.id = v.link_id WHERE l.workspace_id = $1 \
             AND v.day >= $2 AND v.day <= $3 AND v.bot = 0) AS visitors",
        ))
        .bind(workspace_id)
        .bind(from_day)
        .bind(to_day)
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from)
    }
}

#[cfg(test)]
mod tests;
