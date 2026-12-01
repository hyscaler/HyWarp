// SPDX-License-Identifier: AGPL-3.0-or-later

//! A workspace's dashboard (docs/API.md): its links' clicks over a range of
//! days and the range before it, its links with the most clicks, and with
//! detailed analytics its visitors. Like a link's statistics it is for the
//! workspace's members only: anyone else, a site admin included, gets
//! `404`.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query};
use axum::response::{IntoResponse, Response};
use hywarp_db::DayClicks;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::links;
use crate::{Actor, ApiError};

/// Days answered when none are asked for.
const DEFAULT_DAYS: i64 = 30;

/// Most days one request may ask for.
const MAX_DAYS: i64 = 366;

/// Links listed by their clicks.
const TOP_LINKS: i64 = 5;

#[derive(Deserialize)]
pub(crate) struct SummaryQuery {
    days: Option<i64>,
}

/// `GET /api/v1/workspaces/{id}/summary?days=`: for every member of the
/// workspace, its live links, the clicks of all its links per UTC day over
/// the last `days` days (30 by default, 1 to 366, today included) and over
/// the same number of days before them, its live links with the most
/// clicks in the range, and while detailed analytics are on its visitors
/// and, with a GeoIP database, its people's clicks per country.
pub(crate) async fn summary(
    authed: Actor,
    Path(workspace_id): Path<i64>,
    Query(query): Query<SummaryQuery>,
) -> Result<Response, ApiError> {
    links::role_in(&authed, workspace_id).await?;
    let db = &authed.ready.db;
    let links = db.count_links(workspace_id).await?;
    let days = query.days.unwrap_or(DEFAULT_DAYS).clamp(1, MAX_DAYS);
    let to = hywarp_links::day_of(authed.now);
    let from = to - (days - 1);
    let before = from - days;
    let counted: HashMap<i64, DayClicks> = db
        .workspace_clicks_per_day(workspace_id, before, to)
        .await?
        .into_iter()
        .map(|row| (row.day, row))
        .collect();
    let sum = |days: std::ops::RangeInclusive<i64>, bots: bool| -> i64 {
        days.filter_map(|day| counted.get(&day))
            .map(|c| if bots { c.bots } else { c.clicks })
            .sum()
    };
    let series: Vec<Value> = (from..=to)
        .map(|day| {
            let (clicks, bots) = counted.get(&day).map_or((0, 0), |c| (c.clicks, c.bots));
            json!({ "day": hywarp_links::day_label(day), "clicks": clicks, "bots": bots })
        })
        .collect();
    let base = authed.ready.config.server.link_base();
    let top_links: Vec<Value> = db
        .workspace_top_links(workspace_id, from, to, TOP_LINKS)
        .await?
        .iter()
        .map(|link| {
            json!({
                "id": link.id,
                "slug": link.slug,
                "short_url": format!("{base}/{}", link.slug),
                "title": link.title,
                "clicks": link.clicks,
            })
        })
        .collect();
    let detailed = authed.ready.config.analytics.detailed;
    let visitors = if detailed {
        json!(db.workspace_visitors(workspace_id, from, to).await?)
    } else {
        Value::Null
    };
    // People's clicks per country, for the map: only with a GeoIP
    // database in use, which is what places clicks.
    let countries = if detailed && authed.ready.geo.current().await.is_some() {
        let shares = db.workspace_countries(workspace_id, from, to).await?;
        let shares: Vec<Value> = shares
            .iter()
            .map(|share| json!({ "name": share.name, "clicks": share.clicks }))
            .collect();
        json!(shares)
    } else {
        Value::Null
    };
    Ok(Json(json!({
        "workspace_id": workspace_id,
        "link_base": base,
        "links": links,
        "from": hywarp_links::day_label(from),
        "to": hywarp_links::day_label(to),
        "range_clicks": sum(from..=to, false),
        "range_bots": sum(from..=to, true),
        "previous_clicks": sum(before..=from - 1, false),
        "previous_bots": sum(before..=from - 1, true),
        "series": series,
        "top_links": top_links,
        "visitors": visitors,
        "countries": countries,
    }))
    .into_response())
}
