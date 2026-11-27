// SPDX-License-Identifier: AGPL-3.0-or-later

//! Click statistics (docs/adr/0013-click-statistics.md).
//!
//! A click is counted per link, UTC day, referrer host and bot flag, and
//! nothing else: no address, no user agent, no full referrer. The counters
//! are events, so they have no soft delete and no history, and no foreign
//! key: a deleted link keeps its counts.

use std::future::Future;
use std::pin::Pin;

use crate::{Db, DbError};

/// Most distinct referrer hosts one link keeps per day. Further hosts that
/// day count under the empty host, so a sender of forged `Referer` headers
/// cannot grow the table without bound.
pub const MAX_HOSTS_PER_DAY: i64 = 25;

/// One click to count.
#[derive(Clone, Copy, Debug)]
pub struct Click<'a> {
    /// The link that redirected.
    pub link_id: i64,
    /// Unix seconds; the UTC day of it is counted.
    pub at: i64,
    /// The referrer's host, already validated and lower-cased; empty when
    /// unknown.
    pub referrer_host: &'a str,
    /// Whether the visitor looks like a program.
    pub bot: bool,
}

impl Click<'_> {
    /// The UTC day counted, as days since 1970-01-01.
    fn day(&self) -> i64 {
        self.at.div_euclid(86_400)
    }
}

/// A link's clicks on one UTC day.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct DayClicks {
    /// Days since 1970-01-01.
    pub day: i64,
    /// Every click that day.
    pub clicks: i64,
    /// Of them, the ones by programs.
    pub bots: i64,
}

/// A link's clicks from one referrer host.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct HostClicks {
    /// The host.
    pub host: String,
    /// Its clicks.
    pub clicks: i64,
}

impl Db {
    /// Counts a click: an update of its row, or an insert when it has none
    /// yet.
    pub async fn record_click(&self, click: &Click<'_>) -> Result<(), DbError> {
        self.bump(click, Box::pin(async {})).await
    }

    /// [`record_click`](Db::record_click), with `between` awaited after the
    /// update found no row and before the insert, so a test can make
    /// another writer insert it first. Boxed so that there is one copy of this
    /// code to cover, not one per test.
    async fn bump(
        &self,
        click: &Click<'_>,
        between: Pin<Box<dyn Future<Output = ()> + Send + '_>>,
    ) -> Result<(), DbError> {
        if self.add_click(click, click.referrer_host).await? {
            return Ok(());
        }
        between.await;
        let host = if !click.referrer_host.is_empty()
            && self.hosts_of_the_day(click).await? >= MAX_HOSTS_PER_DAY
        {
            ""
        } else {
            click.referrer_host
        };
        match self.insert_click(click, host).await {
            // Another click inserted the row since the update (or, over the
            // cap, an earlier one made the no-host row): it is there now.
            Err(DbError::Conflict) => self.add_click(click, host).await.map(drop),
            inserted => inserted,
        }
    }

    /// Adds one to the row of `click` under `host`; whether it exists.
    async fn add_click(&self, click: &Click<'_>, host: &str) -> Result<bool, DbError> {
        sqlx::query(self.sql(
            "UPDATE link_clicks SET clicks = clicks + 1, updated_at = $1 \
             WHERE link_id = $2 AND day = $3 AND referrer_host = $4 AND bot = $5",
        ))
        .bind(click.at)
        .bind(click.link_id)
        .bind(click.day())
        .bind(host)
        .bind(i32::from(click.bot))
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected() > 0)
        .map_err(DbError::from)
    }

    async fn insert_click(&self, click: &Click<'_>, host: &str) -> Result<(), DbError> {
        sqlx::query(self.sql(
            "INSERT INTO link_clicks (link_id, day, referrer_host, bot, clicks, created_at, \
             updated_at) VALUES ($1, $2, $3, $4, 1, $5, $6)",
        ))
        .bind(click.link_id)
        .bind(click.day())
        .bind(host)
        .bind(i32::from(click.bot))
        .bind(click.at)
        .bind(click.at)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(DbError::from)
    }

    /// How many distinct referrer hosts the link has counted that day.
    async fn hosts_of_the_day(&self, click: &Click<'_>) -> Result<i64, DbError> {
        sqlx::query_scalar(self.sql(
            "SELECT COUNT(DISTINCT referrer_host) FROM link_clicks \
             WHERE link_id = $1 AND day = $2 AND referrer_host <> ''",
        ))
        .bind(click.link_id)
        .bind(click.day())
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// A link's clicks on each day from `from_day` to `to_day`, both
    /// included, oldest first; days without clicks are left out.
    pub async fn clicks_per_day(
        &self,
        link_id: i64,
        from_day: i64,
        to_day: i64,
    ) -> Result<Vec<DayClicks>, DbError> {
        sqlx::query_as::<_, DayClicks>(self.sql(
            "SELECT day, CAST(SUM(clicks) AS BIGINT) AS clicks, \
             CAST(SUM(CASE WHEN bot = 1 THEN clicks ELSE 0 END) AS BIGINT) AS bots \
             FROM link_clicks WHERE link_id = $1 AND day >= $2 AND day <= $3 \
             GROUP BY day ORDER BY day",
        ))
        .bind(link_id)
        .bind(from_day)
        .bind(to_day)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The `limit` referrer hosts with the most clicks from `from_day` to
    /// `to_day`, both included, most first; clicks without a host are left
    /// out.
    pub async fn top_referrers(
        &self,
        link_id: i64,
        from_day: i64,
        to_day: i64,
        limit: i64,
    ) -> Result<Vec<HostClicks>, DbError> {
        sqlx::query_as::<_, HostClicks>(self.sql(
            "SELECT referrer_host AS host, CAST(SUM(clicks) AS BIGINT) AS clicks \
             FROM link_clicks WHERE link_id = $1 AND day >= $2 AND day <= $3 \
             AND referrer_host <> '' GROUP BY referrer_host \
             ORDER BY SUM(clicks) DESC, referrer_host LIMIT $4",
        ))
        .bind(link_id)
        .bind(from_day)
        .bind(to_day)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }
}

#[cfg(test)]
mod tests;
