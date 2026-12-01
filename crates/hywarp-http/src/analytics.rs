// SPDX-License-Identifier: AGPL-3.0-or-later

//! A link's analytics page (docs/API.md,
//! docs/adr/0022-detailed-analytics.md): the counted clicks of ADR 0013
//! over a range of days, and with detailed analytics on the visitors,
//! devices, places and single clicks kept for it.
//!
//! Like the statistics, all of it is for members of the link's workspace
//! only: a non-member, a site admin included, gets `404`, and nothing here
//! is logged but who asked.
//!
//! A visitor's address and user agent are personal data. They are kept to
//! count visitors by and answered to nobody: not in the breakdowns, not in
//! the list of clicks and not in the export.

use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use hywarp_db::{CityClicks, Dimension, Link, Share, Visit, VisitRange};
use hywarp_links::csv;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::links;
use crate::{Actor, ApiError};

/// Days answered when no range is asked for.
const DEFAULT_DAYS: i64 = 30;

/// Most days one request may ask for.
pub(crate) const MAX_DAYS: i64 = 366;

/// Values listed in each breakdown.
const TOP: i64 = 10;

/// Countries answered for the map: more than there are codes (about 250).
const COUNTRIES_MAX: i64 = 300;

/// Clicks on a page of the list when none is asked for, and at most.
const PAGE: i64 = 50;
const PAGE_MAX: i64 = 200;

/// Most clicks one export holds: the newest in the range.
pub(crate) const EXPORT_MAX: i64 = 50_000;

/// The columns of the export.
const COLUMNS: [&str; 10] = [
    "time",
    "device",
    "system",
    "browser",
    "referrer",
    "bot",
    "screen_width",
    "screen_height",
    "country",
    "city",
];

/// A range of UTC days as asked for: `YYYY-MM-DD`, both included.
#[derive(Deserialize)]
pub(crate) struct RangeQuery {
    from: Option<String>,
    to: Option<String>,
}

/// The day number of a `YYYY-MM-DD` date in `field`.
fn day(field: &'static str, date: &str) -> Result<i64, ApiError> {
    Some(date)
        .filter(|date| date.len() == 10)
        .and_then(hywarp_links::parse_utc)
        .map(hywarp_links::day_of)
        .ok_or_else(|| ApiError::field(field, "Write the date as YYYY-MM-DD."))
}

/// The first and last day asked for: `to` is today (UTC) and `from` 29
/// days before `to` unless given. At most [`MAX_DAYS`] days, in order.
pub(crate) fn range(query: &RangeQuery, now: i64) -> Result<(i64, i64), ApiError> {
    let to = match &query.to {
        Some(date) => day("to", date)?,
        None => hywarp_links::day_of(now),
    };
    let from = match &query.from {
        Some(date) => day("from", date)?,
        None => to - (DEFAULT_DAYS - 1),
    };
    if from > to {
        Err(ApiError::field(
            "from",
            "Choose a start on or before the end.",
        ))
    } else if to - from >= MAX_DAYS {
        Err(ApiError::field(
            "from",
            format!("Choose at most {MAX_DAYS} days."),
        ))
    } else {
        Ok((from, to))
    }
}

/// A link, live or deleted, in a workspace the caller is a member of;
/// `404` otherwise, also for a site admin.
async fn member_link(authed: &Actor, id: i64) -> Result<Link, ApiError> {
    let link = authed
        .ready
        .db
        .link(id)
        .await?
        .ok_or_else(ApiError::not_found)?;
    links::role_in(authed, link.workspace_id).await?;
    Ok(link)
}

/// [`member_link`] and the range asked for, while detailed analytics are
/// on; `404` while they are off, when no click rows are shown.
async fn detailed(
    authed: &Actor,
    id: i64,
    query: &RangeQuery,
) -> Result<(Link, VisitRange), ApiError> {
    let link = member_link(authed, id).await?;
    if !authed.ready.config.analytics.detailed {
        return Err(ApiError::not_found());
    }
    let (from_day, to_day) = range(query, authed.now)?;
    let range = VisitRange {
        link_id: link.id,
        from_day,
        to_day,
    };
    Ok((link, range))
}

fn shares_json(shares: &[Share]) -> Vec<Value> {
    shares
        .iter()
        .map(|share| json!({ "name": share.name, "clicks": share.clicks }))
        .collect()
}

/// A city's place in the breakdown: its name, country and clicks, and
/// where it is in degrees to one decimal, when known. Never a single
/// click's.
fn city_json(city: &CityClicks) -> Value {
    let mut out = json!({ "city": city.city, "country": city.country, "clicks": city.clicks });
    if let (Some(lat), Some(lon), Some(fields)) =
        (city.lat_tenths, city.lon_tenths, out.as_object_mut())
    {
        fields.insert("lat".into(), json!(degrees(lat)));
        fields.insert("lon".into(), json!(degrees(lon)));
    }
    out
}

/// Tenths of a degree as degrees.
fn degrees(tenths: i64) -> f64 {
    tenths as f64 / 10.0
}

/// What detailed analytics kept of people's clicks in `range`. Countries
/// and cities are read only while a GeoIP database is in use.
async fn detail_json(authed: &Actor, range: VisitRange) -> Result<Value, ApiError> {
    let db = &authed.ready.db;
    let geo = authed.ready.geo.current().await;
    let location = geo.is_some();
    // DB-IP's licence asks for a link to it wherever its places show.
    let attribution = geo.filter(|geo| geo.by_dbip()).map(|_| "db-ip");
    let pending = !location && authed.ready.geo.downloads();
    let visitors = db.visitors(range).await?;
    let devices = db.visit_shares(Dimension::Device, range, TOP).await?;
    let systems = db.visit_shares(Dimension::Os, range, TOP).await?;
    let browsers = db.visit_shares(Dimension::Browser, range, TOP).await?;
    let screens = db.visit_screens(range, TOP).await?;
    let (all_countries, cities) = if location {
        (
            db.visit_shares(Dimension::Country, range, COUNTRIES_MAX)
                .await?,
            db.visit_cities(range, TOP).await?,
        )
    } else {
        (Vec::new(), Vec::new())
    };
    // The breakdown lists the first of the same order the map shades all of.
    let countries = shares_json(&all_countries);
    let top_countries: Vec<&Value> = countries.iter().take(TOP as usize).collect();
    let screens: Vec<Value> = screens
        .iter()
        .map(|s| json!({ "width": s.width, "height": s.height, "clicks": s.clicks }))
        .collect();
    let cities: Vec<Value> = cities.iter().map(city_json).collect();
    Ok(json!({
        "retention_days": authed.ready.config.analytics.retention_days,
        "location": location,
        "location_pending": pending,
        "location_attribution": attribution,
        "visitors": visitors,
        "devices": shares_json(&devices),
        "systems": shares_json(&systems),
        "browsers": shares_json(&browsers),
        "screens": screens,
        "countries": top_countries,
        "countries_all": countries,
        "cities": cities,
    }))
}

/// `GET /api/v1/links/{id}/analytics?from=&to=`: what
/// `GET /api/v1/links/{id}/stats` answers for the range, the link's
/// `workspace_id`, `slug`, `target_url` and whether it is `deleted`, and
/// `detail`: `null` while detailed analytics are
/// off, else the visitors and breakdowns of people's clicks in the range.
/// For every member of the link's workspace, viewers too; others `404`.
pub(crate) async fn summary(
    authed: Actor,
    Path(id): Path<i64>,
    Query(query): Query<RangeQuery>,
) -> Result<Response, ApiError> {
    let link = member_link(&authed, id).await?;
    let (from_day, to_day) = range(&query, authed.now)?;
    let mut stats = links::range_stats(&authed, &link, from_day, to_day).await?;
    let detail = if authed.ready.config.analytics.detailed {
        let range = VisitRange {
            link_id: id,
            from_day,
            to_day,
        };
        detail_json(&authed, range).await?
    } else {
        Value::Null
    };
    stats.insert("workspace_id".into(), json!(link.workspace_id));
    stats.insert("slug".into(), json!(link.slug));
    stats.insert("target_url".into(), json!(link.target_url));
    stats.insert("deleted".into(), json!(link.deleted_at.is_some()));
    stats.insert("detail".into(), detail);
    Ok(Json(stats).into_response())
}

fn visit_json(visit: &Visit) -> Value {
    json!({
        "id": visit.id,
        "at": visit.clicked_at,
        "device": visit.device,
        "system": visit.os,
        "browser": visit.browser,
        "referrer_host": visit.referrer_host,
        "bot": visit.bot != 0,
        "screen_width": visit.screen_width,
        "screen_height": visit.screen_height,
        "country": visit.country,
        "city": visit.city,
    })
}

#[derive(Deserialize)]
pub(crate) struct ClicksQuery {
    from: Option<String>,
    to: Option<String>,
    before: Option<i64>,
    limit: Option<i64>,
}

/// `GET /api/v1/links/{id}/clicks?from=&to=&before=&limit=`: the single
/// clicks kept in the range, bots too, newest first, without the
/// visitor's address or user agent: `limit` of them (50 by default, at
/// most 200) with an ID below `before`. `next` is the
/// `before` of the following page, `null` on the last. For every member of
/// the link's workspace; `404` for others and while detailed analytics
/// are off.
pub(crate) async fn clicks(
    authed: Actor,
    Path(id): Path<i64>,
    Query(query): Query<ClicksQuery>,
) -> Result<Response, ApiError> {
    let asked = RangeQuery {
        from: query.from,
        to: query.to,
    };
    let (_, range) = detailed(&authed, id, &asked).await?;
    let limit = query.limit.unwrap_or(PAGE).clamp(1, PAGE_MAX);
    let before = query.before.unwrap_or(i64::MAX);
    // One more than asked for tells whether a page follows.
    let mut found = authed.ready.db.visits(range, before, limit + 1).await?;
    let shown = usize::try_from(limit).unwrap_or(usize::MAX);
    let more = found.len() > shown;
    found.truncate(shown);
    let next = found.last().filter(|_| more).map(|visit| visit.id);
    let items: Vec<Value> = found.iter().map(visit_json).collect();
    Ok(Json(json!({ "items": items, "next": next })).into_response())
}

/// `GET /api/v1/links/{id}/clicks.csv?from=&to=`: the clicks of
/// [`clicks`] as a CSV download, the newest [`EXPORT_MAX`] of the range,
/// with times in UTC. Cells that a spreadsheet would run as a formula
/// start with `'`. The export is written to the audit log, in the link's
/// workspace.
pub(crate) async fn export(
    authed: Actor,
    Path(id): Path<i64>,
    Query(query): Query<RangeQuery>,
) -> Result<Response, ApiError> {
    let (link, range) = detailed(&authed, id, &query).await?;
    let found = authed.ready.db.visits(range, i64::MAX, EXPORT_MAX).await?;
    // A byte order mark, so spreadsheets read the file as UTF-8.
    let mut out = String::from("\u{feff}");
    csv::write_record(&mut out, &COLUMNS);
    let number = |side: Option<i64>| side.map(|side| side.to_string()).unwrap_or_default();
    for visit in &found {
        let time = hywarp_links::utc_label(visit.clicked_at);
        let bot = if visit.bot != 0 { "true" } else { "false" };
        let (width, height) = (number(visit.screen_width), number(visit.screen_height));
        csv::write_record(
            &mut out,
            &[
                &time,
                &visit.device,
                &visit.os,
                &visit.browser,
                &visit.referrer_host,
                bot,
                &width,
                &height,
                &visit.country,
                &visit.city,
            ],
        );
    }
    links::record(&authed, "link.clicks_exported", &link).await;
    // Computed outside the macro, which skips its fields when nothing logs.
    let count = found.len();
    let by = authed.id();
    tracing::info!(by, link_id = id, count, "clicks exported");
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/csv; charset=utf-8"),
            ),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"clicks.csv\""),
            ),
        ],
        out,
    )
        .into_response())
}
