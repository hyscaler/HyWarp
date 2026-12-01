// SPDX-License-Identifier: AGPL-3.0-or-later

//! Detailed analytics (docs/adr/0022-detailed-analytics.md): one row per
//! click, written only while an installation has turned them on.
//!
//! The rows hold personal data (the visitor's address and user agent), so
//! they are deleted for good once they are older than the retention the
//! installation chose. Like the counters of [`crate::Click`] they are
//! events: no soft delete, no history, no foreign key.
//!
//! The address and the user agent are written, never read back: no query
//! here answers either, so no route can show them. They are blanked once
//! the installation's identifier period ends, and visitors are counted by
//! a key of the day (the [`NewVisit::visitor`]) that outlives them.

use crate::{Db, DbError};

/// Most rows one link keeps per UTC day. Further clicks that day are still
/// counted (ADR 0013) but leave no row, so a flood of one link cannot grow
/// the table without bound.
pub const MAX_VISITS_PER_DAY: i64 = 10_000;

/// One click to keep a row of. Every text is already validated and capped.
#[derive(Clone, Copy, Debug)]
pub struct NewVisit<'a> {
    /// The link that redirected.
    pub link_id: i64,
    /// Unix seconds.
    pub at: i64,
    /// The visitor's address; empty when unknown.
    pub ip: &'a str,
    /// The `User-Agent`, capped.
    pub user_agent: &'a str,
    /// `phone`, `tablet`, `desktop` or `other`.
    pub device: &'a str,
    /// The operating system's name.
    pub os: &'a str,
    /// The browser's name.
    pub browser: &'a str,
    /// The referrer's host; empty when unknown.
    pub referrer_host: &'a str,
    /// Whether the visitor looks like a program.
    pub bot: bool,
    /// ISO 3166-1 alpha-2; empty when unknown.
    pub country: &'a str,
    /// The city's name; empty when unknown.
    pub city: &'a str,
    /// The latitude of the place, in tenths of a degree; `None` when
    /// unknown.
    pub lat_tenths: Option<i64>,
    /// The longitude, in tenths of a degree.
    pub lon_tenths: Option<i64>,
    /// SHA-256 of the token the browser reports its screen size with.
    pub screen_token: Option<&'a str>,
    /// The visitor's key of the day, made of the day's secret, the address
    /// and the user agent ([`Db::visitor_salt`]); empty when unknown.
    pub visitor: &'a str,
}

/// A kept click, as the members of its link's workspace may see it:
/// without the visitor's address and user agent.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Visit {
    /// Its ID; later clicks have larger ones.
    pub id: i64,
    /// Unix seconds.
    pub clicked_at: i64,
    /// `phone`, `tablet`, `desktop` or `other`.
    pub device: String,
    /// The operating system.
    pub os: String,
    /// The browser.
    pub browser: String,
    /// The referrer's host; empty when unknown.
    pub referrer_host: String,
    /// 1 for a program, else 0.
    pub bot: i64,
    /// The screen's width in CSS pixels, when the browser reported it.
    pub screen_width: Option<i64>,
    /// The screen's height.
    pub screen_height: Option<i64>,
    /// ISO 3166-1 alpha-2; empty when unknown.
    pub country: String,
    /// The city's name; empty when unknown.
    pub city: String,
}

/// What people's clicks are counted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    /// The kind of device.
    Device,
    /// The operating system.
    Os,
    /// The browser.
    Browser,
    /// The country.
    Country,
}

/// People's clicks with one value of a [`Dimension`].
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Share {
    /// The value.
    pub name: String,
    /// Its clicks.
    pub clicks: i64,
}

/// People's clicks from one city.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct CityClicks {
    /// The city's name.
    pub city: String,
    /// Its country, ISO 3166-1 alpha-2.
    pub country: String,
    /// Its clicks.
    pub clicks: i64,
    /// Where it is, in tenths of a degree, when its clicks' places said.
    pub lat_tenths: Option<i64>,
    /// Where it is, in tenths of a degree.
    pub lon_tenths: Option<i64>,
}

/// People's clicks from one screen size.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct ScreenClicks {
    /// CSS pixels.
    pub width: i64,
    /// CSS pixels.
    pub height: i64,
    /// Its clicks.
    pub clicks: i64,
}

/// A link and a range of UTC days, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisitRange {
    /// The link.
    pub link_id: i64,
    /// The first day.
    pub from_day: i64,
    /// The last day.
    pub to_day: i64,
}

impl Db {
    /// Keeps a row of a click, unless its link already has
    /// [`MAX_VISITS_PER_DAY`] that day; whether it was kept.
    pub async fn record_visit(&self, visit: &NewVisit<'_>) -> Result<bool, DbError> {
        let day = visit.at.div_euclid(86_400);
        sqlx::query(self.sql(
            "INSERT INTO link_visits (link_id, clicked_at, day, ip, user_agent, device, os, \
             browser, referrer_host, bot, country, city, lat_tenths, lon_tenths, screen_token, \
             visitor) \
             SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16 \
             WHERE (SELECT COUNT(*) FROM link_visits WHERE link_id = $17 AND day = $18) < $19",
        ))
        .bind(visit.link_id)
        .bind(visit.at)
        .bind(day)
        .bind(visit.ip)
        .bind(visit.user_agent)
        .bind(visit.device)
        .bind(visit.os)
        .bind(visit.browser)
        .bind(visit.referrer_host)
        .bind(i64::from(visit.bot))
        .bind(visit.country)
        .bind(visit.city)
        .bind(visit.lat_tenths)
        .bind(visit.lon_tenths)
        .bind(visit.screen_token)
        .bind(visit.visitor)
        .bind(visit.link_id)
        .bind(day)
        .bind(MAX_VISITS_PER_DAY)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected() > 0)
        .map_err(DbError::from)
    }

    /// Writes the screen size a browser reported into the click whose
    /// token hashes to `token_hash`, if it was made at `since` or later,
    /// and uses the token up; whether there was such a click.
    pub async fn set_visit_screen(
        &self,
        token_hash: &str,
        width: i64,
        height: i64,
        since: i64,
    ) -> Result<bool, DbError> {
        sqlx::query(self.sql(
            "UPDATE link_visits SET screen_width = $1, screen_height = $2, screen_token = NULL \
             WHERE screen_token = $3 AND clicked_at >= $4",
        ))
        .bind(width)
        .bind(height)
        .bind(token_hash)
        .bind(since)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected() > 0)
        .map_err(DbError::from)
    }

    /// Deletes, for good, the rows of clicks made before `before`; how
    /// many.
    pub async fn delete_visits_before(&self, before: i64) -> Result<u64, DbError> {
        sqlx::query(self.sql("DELETE FROM link_visits WHERE clicked_at < $1"))
            .bind(before)
            .execute(&self.pool)
            .await
            .map(|done| done.rows_affected())
            .map_err(DbError::from)
    }

    /// Blanks the address and the user agent of the rows of clicks made
    /// before `before`, keeping the rows; how many were blanked.
    pub async fn blank_visit_identifiers_before(&self, before: i64) -> Result<u64, DbError> {
        sqlx::query(self.sql(
            "UPDATE link_visits SET ip = '', user_agent = '' \
             WHERE clicked_at < $1 AND (ip <> '' OR user_agent <> '')",
        ))
        .bind(before)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected())
        .map_err(DbError::from)
    }

    /// The secret of the UTC day `day` that visitor keys are made with:
    /// the one stored, or else `candidate`, stored now. Of two servers
    /// storing one at once, one insert fails on the key and both read the
    /// other's.
    pub async fn visitor_salt(
        &self,
        day: i64,
        candidate: &str,
        now: i64,
    ) -> Result<String, DbError> {
        // A failed insert is the other server's row, or a fault the read
        // below meets too.
        let _ = sqlx::query(self.sql(
            "INSERT INTO visitor_salts (day, salt, created_at) SELECT $1, $2, $3 \
             WHERE NOT EXISTS (SELECT 1 FROM visitor_salts WHERE day = $4)",
        ))
        .bind(day)
        .bind(candidate)
        .bind(now)
        .bind(day)
        .execute(&self.pool)
        .await;
        sqlx::query_scalar(self.sql("SELECT salt FROM visitor_salts WHERE day = $1"))
            .bind(day)
            .fetch_one(&self.pool)
            .await
            .map_err(DbError::from)
    }

    /// Deletes the secrets of the days before `day`; how many.
    pub async fn delete_visitor_salts_before(&self, day: i64) -> Result<u64, DbError> {
        sqlx::query(self.sql("DELETE FROM visitor_salts WHERE day < $1"))
            .bind(day)
            .execute(&self.pool)
            .await
            .map(|done| done.rows_affected())
            .map_err(DbError::from)
    }

    /// Deletes, for good, every click row of one visitor: the rows whose
    /// address is `address` or `mapped`, the same address as a dual-stack
    /// socket writes it. Both are compared as stored; how many rows went.
    pub async fn delete_visits_from(&self, address: &str, mapped: &str) -> Result<u64, DbError> {
        sqlx::query(self.sql("DELETE FROM link_visits WHERE ip = $1 OR ip = $2"))
            .bind(address)
            .bind(mapped)
            .execute(&self.pool)
            .await
            .map(|done| done.rows_affected())
            .map_err(DbError::from)
    }

    /// How many visitors clicked in `range`, each counted once a day: the
    /// distinct keys of the day among people's clicks, summed over the
    /// days. A row kept before visitors had keys counts by its address and
    /// user agent instead, while it still has them.
    pub async fn visitors(&self, range: VisitRange) -> Result<i64, DbError> {
        sqlx::query_scalar(self.sql(
            "SELECT COUNT(*) FROM (SELECT DISTINCT day, visitor, \
             CASE WHEN visitor = '' THEN ip ELSE '' END AS ip, \
             CASE WHEN visitor = '' THEN user_agent ELSE '' END AS user_agent \
             FROM link_visits \
             WHERE link_id = $1 AND day >= $2 AND day <= $3 AND bot = 0) AS visitors",
        ))
        .bind(range.link_id)
        .bind(range.from_day)
        .bind(range.to_day)
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The `limit` values of `dimension` with the most clicks by people in
    /// `range`, most first; clicks with an empty value are left out.
    pub async fn visit_shares(
        &self,
        dimension: Dimension,
        range: VisitRange,
        limit: i64,
    ) -> Result<Vec<Share>, DbError> {
        let statement = match dimension {
            Dimension::Device => {
                "SELECT device AS name, COUNT(*) AS clicks FROM link_visits \
                 WHERE link_id = $1 AND day >= $2 AND day <= $3 AND bot = 0 AND device <> '' \
                 GROUP BY device ORDER BY COUNT(*) DESC, device LIMIT $4"
            }
            Dimension::Os => {
                "SELECT os AS name, COUNT(*) AS clicks FROM link_visits \
                 WHERE link_id = $1 AND day >= $2 AND day <= $3 AND bot = 0 AND os <> '' \
                 GROUP BY os ORDER BY COUNT(*) DESC, os LIMIT $4"
            }
            Dimension::Browser => {
                "SELECT browser AS name, COUNT(*) AS clicks FROM link_visits \
                 WHERE link_id = $1 AND day >= $2 AND day <= $3 AND bot = 0 AND browser <> '' \
                 GROUP BY browser ORDER BY COUNT(*) DESC, browser LIMIT $4"
            }
            Dimension::Country => {
                "SELECT country AS name, COUNT(*) AS clicks FROM link_visits \
                 WHERE link_id = $1 AND day >= $2 AND day <= $3 AND bot = 0 AND country <> '' \
                 GROUP BY country ORDER BY COUNT(*) DESC, country LIMIT $4"
            }
        };
        sqlx::query_as::<_, Share>(self.sql(statement))
            .bind(range.link_id)
            .bind(range.from_day)
            .bind(range.to_day)
            .bind(limit)
            .fetch_all(&self.pool)
            .await
            .map_err(DbError::from)
    }

    /// The `limit` cities with the most clicks by people in `range`, most
    /// first, with where they are; clicks without a city are left out.
    pub async fn visit_cities(
        &self,
        range: VisitRange,
        limit: i64,
    ) -> Result<Vec<CityClicks>, DbError> {
        sqlx::query_as::<_, CityClicks>(self.sql(
            "SELECT city, country, COUNT(*) AS clicks, MAX(lat_tenths) AS lat_tenths, \
             MAX(lon_tenths) AS lon_tenths FROM link_visits \
             WHERE link_id = $1 AND day >= $2 AND day <= $3 AND bot = 0 AND city <> '' \
             GROUP BY city, country ORDER BY COUNT(*) DESC, city, country LIMIT $4",
        ))
        .bind(range.link_id)
        .bind(range.from_day)
        .bind(range.to_day)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// The `limit` screen sizes with the most clicks by people in `range`,
    /// most first; clicks whose browser did not report one are left out.
    pub async fn visit_screens(
        &self,
        range: VisitRange,
        limit: i64,
    ) -> Result<Vec<ScreenClicks>, DbError> {
        sqlx::query_as::<_, ScreenClicks>(self.sql(
            "SELECT screen_width AS width, screen_height AS height, COUNT(*) AS clicks \
             FROM link_visits WHERE link_id = $1 AND day >= $2 AND day <= $3 AND bot = 0 \
             AND screen_width IS NOT NULL AND screen_height IS NOT NULL \
             GROUP BY screen_width, screen_height \
             ORDER BY COUNT(*) DESC, screen_width, screen_height LIMIT $4",
        ))
        .bind(range.link_id)
        .bind(range.from_day)
        .bind(range.to_day)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Up to `limit` clicks in `range` with an ID below `before`, newest
    /// first, bots included.
    pub async fn visits(
        &self,
        range: VisitRange,
        before: i64,
        limit: i64,
    ) -> Result<Vec<Visit>, DbError> {
        sqlx::query_as::<_, Visit>(self.sql(
            "SELECT id, clicked_at, device, os, browser, referrer_host, bot, \
             screen_width, screen_height, country, city FROM link_visits \
             WHERE link_id = $1 AND day >= $2 AND day <= $3 AND id < $4 \
             ORDER BY id DESC LIMIT $5",
        ))
        .bind(range.link_id)
        .bind(range.from_day)
        .bind(range.to_day)
        .bind(before)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }
}

#[cfg(test)]
mod tests;
