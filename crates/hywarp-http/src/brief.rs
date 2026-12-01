// SPDX-License-Identifier: AGPL-3.0-or-later

//! The brief page a browser gets in place of a `302` while detailed
//! analytics are on, and the report of its screen size
//! (docs/adr/0022-detailed-analytics.md).
//!
//! The page holds the destination only as escaped HTML attributes and text.
//! Its one script is a constant that reads the destination back from the
//! page, so no part of a destination is ever written into script, and the
//! Content Security Policy allows that script alone, by its hash.

use std::net::IpAddr;

use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hywarp_config::ScreenRule;
use hywarp_db::LinkTarget;
use hywarp_links::agent;
use serde::Deserialize;

use crate::click_queue::{Detail, Screen};
use crate::links::{count_click, escape, page_style, redirect};
use crate::{ApiError, App, ClientIp, Ready};

/// Where the brief page reports the screen size, under `/api/v1`.
pub(crate) const SCREEN_ROUTE: &str = "/visits/screen";

/// [`SCREEN_ROUTE`] as the browser asks for it.
pub(crate) const SCREEN_PATH: &str = "/api/v1/visits/screen";

/// The window screen size reports are counted in per address, in seconds.
pub(crate) const SCREEN_WINDOW: i64 = 60;

/// Most screen size reports one address may send within
/// [`SCREEN_WINDOW`].
pub(crate) const SCREEN_MAX: usize = 60;

/// The length of a screen token: 16 random bytes in base64url.
pub const SCREEN_TOKEN_LEN: usize = 22;

/// Largest width or height a report may name, in CSS pixels.
pub const SCREEN_SIDE_MAX: i64 = 16_384;

/// Largest report, in bytes: a token and two numbers.
pub const SCREEN_REPORT_MAX: usize = 128;

/// The brief page's script. It reads the token and the destination from
/// the page's link, reports the screen size without waiting for an answer,
/// and goes on at once; a browser that cannot report goes on just the
/// same. [`BRIEF_CSP`] holds its SHA-256, so a change here needs one there.
pub(crate) const SCRIPT: &str = r#"(function(){var a=document.getElementById("go");try{navigator.sendBeacon("/api/v1/visits/screen",JSON.stringify({t:a.getAttribute("data-t"),w:screen.width,h:screen.height}))}catch(e){}location.replace(a.href)})();"#;

/// The brief page's Content Security Policy: nothing loads, the one
/// script runs, and the report goes to this host only.
pub(crate) const BRIEF_CSP: &str = "default-src 'none'; \
     script-src 'sha256-pDEJDPUyyUQBU/w+oRiLuRpI83o0vRo2dUj7hgZ8M4g='; \
     style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; \
     frame-ancestors 'none'";

/// The address a click came from, when the connection or the proxy told
/// one that reads as an address.
fn address(ready: &Ready, req: &Request) -> Option<IpAddr> {
    let behind_proxy = ready.config.server.behind_proxy;
    ClientIp::of(req.headers(), req.extensions(), behind_proxy)
        .0
        .parse()
        .ok()
}

/// Counts the click of a `GET` and answers it. With detailed analytics
/// off this is the `302` of ADR 0013. With them on the click also keeps
/// its row, and a browser gets the brief page with a fresh token to report
/// its screen size with, where `ANALYTICS_SCREEN` allows it; crawlers,
/// link previews, command line clients and requests without a user agent
/// keep the `302`, and so does a browser when no token could be made. A
/// request with a privacy signal is only counted, unless
/// `ANALYTICS_HONOUR_GPC=false`.
pub(crate) fn count_and_answer<'a>(
    app: &'a App,
    ready: Ready,
    found: &'a LinkTarget,
    req: &'a Request,
) -> impl Future<Output = Response> + Send + 'a {
    // Read here: a request cannot be held while the click is queued.
    let ip = address(&ready, req);
    answer(app, ready, found, req.headers(), ip)
}

async fn answer(
    app: &App,
    ready: Ready,
    found: &LinkTarget,
    headers: &HeaderMap,
    ip: Option<IpAddr>,
) -> Response {
    let text = |name: header::HeaderName| headers.get(name).and_then(|value| value.to_str().ok());
    let user_agent = text(header::USER_AGENT);
    let analytics = &ready.config.analytics;
    // A visitor whose browser asks not to be tracked is counted and keeps
    // no row and gets no page, whatever kind of client it is.
    let detailed = analytics.detailed && !(analytics.honour_gpc && declines_tracking(headers));
    let browser = detailed && agent::is_browser(user_agent, text(header::ACCEPT));
    let screen = browser && screen_allowed(&ready, ip).await;
    let token = screen
        .then(|| app.random::<16>().ok())
        .flatten()
        .map(|bytes| hywarp_auth::encode_token(&bytes));
    let privacy = crate::public::privacy_link(&ready);
    let page = token
        .as_deref()
        .and_then(|token| brief_page(&found.target_url, token, privacy.as_deref()));
    let detail = detailed.then(|| Detail {
        ip,
        user_agent: agent::capped_user_agent(user_agent.unwrap_or_default()),
        screen_token: page
            .as_ref()
            .and(token.as_deref())
            .map(hywarp_auth::token_hash),
    });
    count_click(app, ready, found.id, headers, detail).await;
    page.unwrap_or_else(|| redirect(&found.target_url))
}

/// Whether the request carries a privacy signal: `Sec-GPC: 1` (Global
/// Privacy Control) or `DNT: 1` (Do Not Track).
pub(crate) fn declines_tracking(headers: &HeaderMap) -> bool {
    ["sec-gpc", "dnt"].into_iter().any(|name| {
        headers
            .get(name)
            .is_some_and(|value| value.as_bytes().trim_ascii() == b"1")
    })
}

/// Whether `ANALYTICS_SCREEN` lets a browser from `ip` get the brief page.
/// Under `outside-europe` the country comes from the GeoIP database in
/// memory, with no outbound call; without a database, an address or a
/// match, the place is unknown and counts as Europe.
async fn screen_allowed(ready: &Ready, ip: Option<IpAddr>) -> bool {
    match ready.config.analytics.screen {
        ScreenRule::Everywhere => true,
        ScreenRule::Never => false,
        ScreenRule::OutsideEurope => {
            let country = ip
                .zip(ready.geo.current().await)
                .map(|(ip, geo)| geo.country(ip))
                .unwrap_or_default();
            crate::geo::screen_allowed_from(&country)
        }
    }
}

/// The brief page for `target`, or `None` when `target` is not an `http`
/// or `https` address (stored targets always are; one that is not gets the
/// plain redirect and never reaches a page).
///
/// Without scripts the page goes on through its `<noscript>` refresh; when
/// the script is blocked or fails, through the one second refresh; and
/// when a browser honours neither, the visitor follows the link, which
/// shows after a moment. It is never cached and never indexed. With
/// `privacy`, the address of the privacy policy, it links to that too
/// (docs/adr/0027-public-pages.md).
pub(crate) fn brief_page(target: &str, token: &str, privacy: Option<&str>) -> Option<Response> {
    if !(target.starts_with("https://") || target.starts_with("http://")) {
        return None;
    }
    let target = escape(target);
    let token = escape(token);
    let privacy = privacy.map_or_else(String::new, |url| {
        format!(
            "<p class=\"note\"><a href=\"{}\" rel=\"noreferrer\">Privacy</a></p>\n",
            escape(url)
        )
    });
    let page = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n\
         <meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"robots\" content=\"noindex\">\n\
         <noscript><meta http-equiv=\"refresh\" content=\"0;url={target}\"></noscript>\n\
         <meta http-equiv=\"refresh\" content=\"1;url={target}\">\n\
         <title>Opening the link</title>\n\
         <style>{style}main{{opacity:0;animation:late 0s .5s forwards}}\
         @keyframes late{{to{{opacity:1}}}}</style>\n</head>\n<body>\n<main>\n\
         <p class=\"note\">This short link goes to</p>\n\
         <p class=\"target\">{target}</p>\n\
         <a class=\"go\" id=\"go\" data-t=\"{token}\" href=\"{target}\" rel=\"nofollow\">Continue to this address</a>\n\
         {privacy}</main>\n<script>{SCRIPT}</script>\n</body>\n</html>\n",
        style = page_style!(),
    );
    Some(
        (
            StatusCode::OK,
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("text/html; charset=utf-8"),
                ),
                (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
                (
                    header::CONTENT_SECURITY_POLICY,
                    HeaderValue::from_static(BRIEF_CSP),
                ),
            ],
            page,
        )
            .into_response(),
    )
}

/// A screen size report as the brief page sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    t: String,
    w: i64,
    h: i64,
}

/// Reads a screen size report: a JSON object of the token `t`, the width
/// `w` and the height `h`, at most [`SCREEN_REPORT_MAX`] bytes. The token
/// must have the shape of one (it is checked against the click later), and
/// each side must be 1 to [`SCREEN_SIDE_MAX`]. Anything else is `None`.
pub fn parse_screen_report(body: &[u8]) -> Option<(String, i64, i64)> {
    if body.len() > SCREEN_REPORT_MAX {
        return None;
    }
    let report: Report = serde_json::from_slice(body).ok()?;
    let token = report.t.len() == SCREEN_TOKEN_LEN
        && report
            .t
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let side = |side: i64| (1..=SCREEN_SIDE_MAX).contains(&side);
    (token && side(report.w) && side(report.h)).then_some((report.t, report.w, report.h))
}

/// `POST /api/v1/visits/screen`: the screen size of the browser a brief
/// page was shown in. It takes no session and no CSRF token: all it can
/// change is the two numbers of the one click whose token it carries, once,
/// within five minutes of that click. The answer is `204` whether the
/// token was good or not, so it tells nothing about tokens; the write
/// happens later, on the click queue. `404` while detailed analytics are
/// off.
pub(crate) async fn screen(
    State(app): State<App>,
    ip: ClientIp,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    let ready = app.ready_state().await?;
    if !ready.config.analytics.detailed {
        return Err(ApiError::not_found());
    }
    let now = app.now();
    {
        let mut limiter = app.inner.screen_limiter.lock().await;
        limiter
            .check(&ip.0, SCREEN_MAX, now)
            .map_err(ApiError::too_many)?;
        limiter.fail(&ip.0, now);
    }
    let (token, width, height) = parse_screen_report(&body).ok_or_else(|| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            "Send a token and a screen size of 1 to 16384 pixels a side.",
        )
    })?;
    let report = Screen {
        ready,
        token_hash: hywarp_auth::token_hash(&token),
        width,
        height,
        at: now,
    };
    app.inner.clicks.screen(report).await;
    Ok(StatusCode::NO_CONTENT)
}
