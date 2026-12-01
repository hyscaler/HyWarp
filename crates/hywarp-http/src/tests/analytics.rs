// SPDX-License-Identifier: AGPL-3.0-or-later

//! Detailed analytics (docs/adr/0022-detailed-analytics.md): the brief
//! page, the screen size report, the rows kept per click, their retention
//! and the analytics API.

use std::time::Duration;

use hywarp_db::{Visit, VisitRange};

use super::links::{create, link, organization, personal};
use super::*;
use crate::brief::{BRIEF_CSP, SCREEN_MAX, SCREEN_PATH, SCRIPT, brief_page};

pub(super) const TOKEN: &str = "a metrics token of thirty-two chars";
pub(super) const FIREFOX: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:120.0) Gecko/20100101 Firefox/120.0";
const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) \
     AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";
pub(super) const HTML: &str = "text/html,application/xhtml+xml,*/*;q=0.8";
/// Detailed analytics, and the brief page for every browser wherever it
/// is: the tests of the page and of the rows. The default, outside Europe
/// only, has tests of its own.
pub(super) const ON: [(&str, &str); 2] = [
    ("ANALYTICS_DETAILED", "true"),
    ("ANALYTICS_SCREEN", "everywhere"),
];
const WITH_PLACES: [(&str, &str); 3] = [
    ("ANALYTICS_DETAILED", "true"),
    ("ANALYTICS_SCREEN", "everywhere"),
    ("GEOIP_DATABASE", "city.mmdb"),
];
pub(super) const DAY: i64 = 86_400;

/// A browser following a link.
pub(super) fn browser(agent: &'static str) -> [(&'static str, &'static str); 2] {
    [("user-agent", agent), ("accept", HTML)]
}

/// Every click row of a link, newest first.
pub(super) async fn rows(world: &World, id: i64) -> Vec<Visit> {
    let all = VisitRange {
        link_id: id,
        from_day: i64::MIN,
        to_day: i64::MAX,
    };
    world.t.db.visits(all, i64::MAX, 100_000).await.unwrap()
}

/// Rows are written after the redirect is answered: waits until the link
/// has `expected` of them.
pub(super) async fn kept(world: &World, id: i64, expected: usize) -> Vec<Visit> {
    for _ in 0..500 {
        let rows = rows(world, id).await;
        if rows.len() == expected {
            return rows;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    unreachable!("link {id} never had {expected} click rows");
}

/// The stored addresses of every click row, newest first: no query of
/// the application answers them.
pub(super) async fn addresses(world: &World) -> Vec<String> {
    let sql = "SELECT ip FROM link_visits ORDER BY id DESC";
    world.t.db.texts_for_tests(sql).await
}

/// A world with a member and their link `Launch`, to
/// `https://example.com/x`.
pub(super) async fn launched(env: &[(&str, &str)]) -> (World, Client, i64) {
    let world = World::with_env(env).await;
    let (ada, id) = launch(&world).await;
    (world, ada, id)
}

/// A member of `world` and their link `Launch`.
async fn launch(world: &World) -> (Client, i64) {
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let id = link(&mut ada, mine, "Launch").await;
    (ada, id)
}

/// Follows `/Launch` from `ip` with `headers`.
pub(super) async fn visit(world: &World, ip: &'static str, headers: &[(&str, &str)]) -> Answer {
    let mut visitor = world.client();
    visitor.ip = ip;
    visitor
        .call_with(Method::GET, "/Launch", None, headers)
        .await
}

pub(super) fn text(answer: &Answer) -> String {
    String::from_utf8(answer.bytes.clone()).unwrap()
}

/// The token a brief page carries.
pub(super) fn token_of(answer: &Answer) -> String {
    assert_eq!(answer.status, StatusCode::OK);
    let page = text(answer);
    let (_, rest) = page.split_once("data-t=\"").unwrap();
    rest.split_once('"').unwrap().0.to_string()
}

/// Reports a screen size as the brief page does: a string, so the browser
/// sends it as plain text.
pub(super) async fn report(world: &World, ip: &'static str, body: &str) -> Answer {
    let mut visitor = world.client();
    visitor.ip = ip;
    let body = ("text/plain;charset=UTF-8", body.as_bytes().to_vec());
    visitor
        .send(Method::POST, SCREEN_PATH, Some(body), &[])
        .await
}

pub(super) fn size(token: &str, width: i64, height: i64) -> String {
    json!({"t": token, "w": width, "h": height}).to_string()
}

pub(super) async fn get(client: &mut Client, id: i64, what: &str) -> Answer {
    let path = format!("/api/v1/links/{id}/{what}");
    client.call(Method::GET, &path, None).await
}

#[tokio::test]
async fn off_by_default_nothing_changes() {
    let (world, mut ada, id) = launched(&[]).await;
    // A browser gets the redirect of ADR 0013, and no row is kept.
    let answer = visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    assert_eq!(answer.header(header::LOCATION), "https://example.com/x");
    for _ in 0..500 {
        if world.t.db.link(id).await.unwrap().unwrap().clicks == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(rows(&world, id).await, []);
    // There is nothing to report a screen size to.
    let token = "A".repeat(crate::SCREEN_TOKEN_LEN);
    let answer = report(&world, "203.0.113.5", &size(&token, 800, 600)).await;
    problem(&answer, StatusCode::NOT_FOUND);
    // The page shows the counters, and says the rest is off.
    let answer = get(&mut ada, id, "analytics").await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    let json = answer.json();
    assert_eq!(json["detail"], Value::Null);
    assert_eq!(json["slug"], "Launch");
    assert_eq!(json["workspace_id"], personal(&mut ada).await);
    assert_eq!(json["target_url"], "https://example.com/x");
    assert_eq!(json["deleted"], false);
    assert_eq!(
        (&json["total"], &json["range_clicks"]),
        (&json!(1), &json!(1))
    );
    assert_eq!(
        (&json["from"], &json["to"]),
        (&json!("2023-10-16"), &json!("2023-11-14"))
    );
    assert_eq!(json["series"].as_array().unwrap().len(), 30);
    assert_eq!(json["referrers"], json!([]));
    // No click rows are shown, even ones kept before it was turned off.
    world
        .t
        .db
        .execute_raw_for_tests(
            "INSERT INTO link_visits (link_id, clicked_at, day, ip) \
             SELECT id, 1700000000, 19675, '203.0.113.5' FROM links",
        )
        .await;
    problem(&get(&mut ada, id, "clicks").await, StatusCode::NOT_FOUND);
    problem(
        &get(&mut ada, id, "clicks.csv").await,
        StatusCode::NOT_FOUND,
    );
    assert_eq!(
        get(&mut ada, id, "analytics").await.json()["detail"],
        Value::Null
    );
}

#[tokio::test]
async fn a_browser_gets_the_brief_page_and_a_program_the_redirect() {
    let (world, _ada, id) = launched(&ON).await;
    let answer = visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        answer.header(header::CONTENT_TYPE),
        "text/html; charset=utf-8"
    );
    assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
    assert_eq!(answer.header(header::CONTENT_SECURITY_POLICY), BRIEF_CSP);
    assert!(answer.header(header::LOCATION).is_empty());
    // The other security headers are the ones every answer gets.
    assert_eq!(answer.header(header::X_FRAME_OPTIONS), "DENY");
    assert_eq!(
        answer.header(header::REFERRER_POLICY),
        "strict-origin-when-cross-origin"
    );
    let page = text(&answer);
    let token = token_of(&answer);
    assert_eq!(token.len(), crate::SCREEN_TOKEN_LEN);
    for part in [
        "<meta name=\"robots\" content=\"noindex\">",
        "<noscript><meta http-equiv=\"refresh\" content=\"0;url=https://example.com/x\"></noscript>",
        "<meta http-equiv=\"refresh\" content=\"1;url=https://example.com/x\">",
        "<p class=\"target\">https://example.com/x</p>",
        " href=\"https://example.com/x\" rel=\"nofollow\">Continue to this address</a>",
        &format!("<script>{SCRIPT}</script>"),
    ] {
        assert!(page.contains(part), "{part} in {page}");
    }
    // Nothing is loaded from anywhere.
    assert!(!page.contains(" src="), "{page}");

    // Programs keep the plain redirect: a command line client, a crawler
    // that asks for a page, no user agent, a browser's agent that asks for
    // no page, and a `HEAD`.
    for headers in [
        &[("user-agent", "curl/8.5.0"), ("accept", "*/*")][..],
        &[
            ("user-agent", "Mozilla/5.0 (compatible; Googlebot/2.1)"),
            ("accept", HTML),
        ],
        &[("accept", HTML)],
        &[("user-agent", FIREFOX)],
    ] {
        let answer = visit(&world, "198.51.100.7", headers).await;
        assert_eq!(answer.status, StatusCode::FOUND, "{headers:?}");
        assert_eq!(answer.header(header::LOCATION), "https://example.com/x");
    }
    let mut visitor = world.client();
    let head = visitor
        .call_with(Method::HEAD, "/Launch", None, &browser(FIREFOX))
        .await;
    assert_eq!(head.status, StatusCode::FOUND);

    // Every `GET` kept its row; the `HEAD` none.
    let rows = kept(&world, id, 5).await;
    let stored = world
        .t
        .db
        .texts_for_tests("SELECT user_agent FROM link_visits ORDER BY id")
        .await;
    let agents: Vec<(&str, &str, i64)> = stored
        .iter()
        .zip(rows.iter().rev())
        .map(|(agent, row)| (agent.as_str(), row.device.as_str(), row.bot))
        .collect();
    assert_eq!(
        agents,
        [
            (FIREFOX, "desktop", 0),
            ("curl/8.5.0", "other", 1),
            ("Mozilla/5.0 (compatible; Googlebot/2.1)", "other", 1),
            ("", "other", 1),
            (FIREFOX, "desktop", 0),
        ]
    );
    let first = rows.last().unwrap();
    assert_eq!(
        *first,
        Visit {
            id: first.id,
            clicked_at: START,
            device: "desktop".into(),
            os: "Linux".into(),
            browser: "Firefox".into(),
            referrer_host: String::new(),
            bot: 0,
            screen_width: None,
            screen_height: None,
            country: String::new(),
            city: String::new(),
        }
    );
    assert_eq!(addresses(&world).await.last().unwrap(), "203.0.113.5");
    assert_eq!(world.t.db.link(id).await.unwrap().unwrap().clicks, 5);
}

/// The hash in the policy is the hash of the script, so the browser runs
/// it and nothing else.
#[test]
fn the_policy_allows_exactly_the_script() {
    let hex = hywarp_auth::token_hash(SCRIPT);
    let digest = data_encoding::HEXLOWER.decode(hex.as_bytes()).unwrap();
    let hash = data_encoding::BASE64.encode(&digest);
    assert!(
        BRIEF_CSP.contains(&format!("script-src 'sha256-{hash}';")),
        "sha256-{hash}"
    );
    assert!(BRIEF_CSP.starts_with("default-src 'none';"));
    assert!(BRIEF_CSP.contains("connect-src 'self';"));
    // The script holds no destination: it reads it from the page.
    assert!(SCRIPT.contains("location.replace(a.href)"));
    assert!(SCRIPT.contains(&format!("sendBeacon(\"{SCREEN_PATH}\"")));
    assert_eq!(
        SCREEN_PATH,
        format!("/api/v1{}", crate::brief::SCREEN_ROUTE)
    );
}

#[tokio::test]
async fn a_hostile_destination_stays_text() {
    let world = World::with_env(&ON).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let target = "https://example.com/?q=\"><script>alert(1)</script>&x='javascript:alert(2)'\
                  ;url=https://evil.example/</noscript><img/src=x>";
    let made = create(
        &mut ada,
        mine,
        json!({"slug": "Launch", "target_url": target}),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    let answer = visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    assert_eq!(answer.header(header::CONTENT_SECURITY_POLICY), BRIEF_CSP);
    let page = text(&answer);
    let escaped = "https://example.com/?q=&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;\
                   &amp;x=&#39;javascript:alert(2)&#39;;url=https://evil.example/\
                   &lt;/noscript&gt;&lt;img/src=x&gt;";
    assert_eq!(page.matches(escaped).count(), 4, "{page}");
    // The one script and the one link are the page's own.
    assert_eq!(page.matches("<script").count(), 1, "{page}");
    assert_eq!(page.matches("</noscript>").count(), 1, "{page}");
    assert_eq!(page.matches("<a ").count(), 1, "{page}");
    assert!(!page.contains("<img"), "{page}");
    assert!(!page.contains("alert(1)</script>"), "{page}");
    assert!(!page.contains("'javascript:"), "{page}");
    assert!(!page.contains("<script>alert"), "{page}");
}

#[tokio::test]
async fn only_web_addresses_get_a_page() {
    for target in [
        "javascript:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "//evil.example/",
        "HTTPS://example.com/",
        " https://example.com/",
        "",
    ] {
        assert!(brief_page(target, "token", None).is_none(), "{target}");
    }
    assert!(brief_page("http://example.com/", "token", None).is_some());
    // A token is escaped like the destination, whatever it holds.
    let page = brief_page("https://example.com/", "\"><b>", None).unwrap();
    let body = axum::body::to_bytes(page.into_body(), 1 << 20)
        .await
        .unwrap();
    let page = String::from_utf8(body.to_vec()).unwrap();
    assert!(page.contains("data-t=\"&quot;&gt;&lt;b&gt;\""), "{page}");

    // A stored destination that is no web address (it cannot be created
    // through the API) gets the redirect it always got, and its click keeps
    // a row without a token.
    let (world, _ada, id) = launched(&ON).await;
    world
        .t
        .db
        .execute_raw_for_tests("UPDATE links SET target_url = 'javascript:alert(1)'")
        .await;
    let answer = visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    assert_eq!(answer.header(header::LOCATION), "javascript:alert(1)");
    kept(&world, id, 1).await;
    assert_eq!(stored_token(&world).await, None);
}

/// The stored token hash of the newest click.
pub(super) async fn stored_token(world: &World) -> Option<String> {
    world
        .t
        .db
        .text_for_tests("SELECT screen_token FROM link_visits ORDER BY id DESC LIMIT 1")
        .await
}

#[tokio::test]
async fn without_randomness_a_browser_gets_the_redirect() {
    let (world, _ada, id) = launched(&[ON[0], ON[1], ("METRICS_TOKEN", TOKEN)]).await;
    world.clock.break_randomness();
    let answer = visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    assert_eq!(answer.header(header::LOCATION), "https://example.com/x");
    // The click is counted; without a secret of the day to make the
    // visitor's key with, its row is lost.
    lost(&world, 1).await;
    assert_eq!(world.t.db.link(id).await.unwrap().unwrap().clicks, 1);
    assert_eq!(rows(&world, id).await, []);
}

#[tokio::test]
async fn the_screen_size_is_reported_once_with_the_token() {
    let (world, _ada, id) = launched(&ON).await;
    let from = "203.0.113.5";
    let token = token_of(&visit(&world, from, &browser(FIREFOX)).await);
    kept(&world, id, 1).await;
    // Only the token's hash is stored.
    assert_eq!(
        stored_token(&world).await,
        Some(hywarp_auth::token_hash(&token))
    );
    // A forged token of the right shape is answered like a good one, and
    // changes nothing.
    let forged = "A".repeat(crate::SCREEN_TOKEN_LEN);
    let answer = report(&world, from, &size(&forged, 800, 600)).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    assert!(answer.bytes.is_empty());
    // The good one writes the size, from any address.
    let answer = report(&world, "198.51.100.7", &size(&token, 1920, 1080)).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    // Replayed, it is answered alike and changes nothing.
    let answer = report(&world, from, &size(&token, 1, 1)).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    // The queue keeps its order: once a later click has its row, the
    // reports before it were handled.
    visit(&world, from, &[("user-agent", "curl/8.5.0")]).await;
    let rows = kept(&world, id, 2).await;
    assert_eq!(
        (rows[1].screen_width, rows[1].screen_height),
        (Some(1920), Some(1080))
    );
    assert_eq!((rows[0].screen_width, rows[0].screen_height), (None, None));
    assert_eq!(stored_token(&world).await, None);

    // A token lasts five minutes: to the second, and no longer.
    let late = token_of(&visit(&world, from, &browser(FIREFOX)).await);
    let in_time = token_of(&visit(&world, from, &browser(IPHONE)).await);
    kept(&world, id, 4).await;
    world.clock.advance(300);
    report(&world, from, &size(&in_time, 390, 844)).await;
    world.clock.advance(1);
    report(&world, from, &size(&late, 1280, 720)).await;
    visit(&world, from, &[("user-agent", "curl/8.5.0")]).await;
    let rows = kept(&world, id, 5).await;
    let sizes: Vec<_> = rows
        .iter()
        .map(|row| (row.screen_width, row.screen_height))
        .collect();
    assert_eq!(
        sizes,
        [
            (None, None),
            (Some(390), Some(844)),
            (None, None),
            (None, None),
            (Some(1920), Some(1080)),
        ]
    );
}

#[tokio::test]
async fn a_report_that_is_not_one_is_refused() {
    let (world, _ada, _id) = launched(&ON).await;
    let token = "A".repeat(crate::SCREEN_TOKEN_LEN);
    let max = crate::SCREEN_SIDE_MAX;
    for body in [
        String::new(),
        "not json".into(),
        "[]".into(),
        json!({"t": token}).to_string(),
        json!({"t": token, "w": "1", "h": 1}).to_string(),
        json!({"t": token, "w": 1.5, "h": 1}).to_string(),
        json!({"t": token, "w": 800, "h": 600, "extra": 1}).to_string(),
        size(&token, 0, 600),
        size(&token, 800, 0),
        size(&token, -800, 600),
        size(&token, max + 1, 600),
        size(&token, 800, max + 1),
        size(&"A".repeat(21), 800, 600),
        size(&format!("{token}A"), 800, 600),
        size(&format!("{}+", "A".repeat(21)), 800, 600),
        size(&format!("{}\"", "A".repeat(21)), 800, 600),
        format!("{}{}", size(&token, 800, 600), " ".repeat(200)),
    ] {
        let answer = report(&world, "203.0.113.5", &body).await;
        let json = problem(&answer, StatusCode::BAD_REQUEST);
        assert_eq!(
            json["detail"], "Send a token and a screen size of 1 to 16384 pixels a side.",
            "{body}"
        );
    }
    // The limits themselves are fine.
    for body in [
        size(&token, 1, 1),
        size(&token, max, max),
        size("abcXYZ0189-_abcXYZ0189", 800, 600),
    ] {
        let answer = report(&world, "198.51.100.7", &body).await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT, "{body}");
    }
    // Only a `POST`.
    let answer = world.client().call(Method::GET, SCREEN_PATH, None).await;
    assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[test]
fn reports_are_read_strictly() {
    let token = "A".repeat(crate::SCREEN_TOKEN_LEN);
    let good = size(&token, 800, 600);
    assert_eq!(
        crate::parse_screen_report(good.as_bytes()),
        Some((token.clone(), 800, 600))
    );
    // Up to the largest report, and not a byte more.
    let pad = |len: usize| format!("{good}{}", " ".repeat(len - good.len()));
    assert!(crate::parse_screen_report(pad(crate::SCREEN_REPORT_MAX).as_bytes()).is_some());
    assert!(crate::parse_screen_report(pad(crate::SCREEN_REPORT_MAX + 1).as_bytes()).is_none());
    assert_eq!(
        (crate::SCREEN_TOKEN_LEN, crate::SCREEN_SIDE_MAX),
        (22, 16_384)
    );
}

#[tokio::test]
async fn reports_are_limited_per_address() {
    let (world, _ada, _id) = launched(&ON).await;
    let token = "A".repeat(crate::SCREEN_TOKEN_LEN);
    let good = size(&token, 800, 600);
    // Reports that are refused count too.
    report(&world, "203.0.113.5", "junk").await;
    for _ in 1..SCREEN_MAX {
        let answer = report(&world, "203.0.113.5", &good).await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT);
    }
    let answer = report(&world, "203.0.113.5", &good).await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(answer.header(header::RETRY_AFTER), "60");
    // Another address is not held back, and a minute later nobody is.
    let answer = report(&world, "198.51.100.7", &good).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    world.clock.advance(59);
    let answer = report(&world, "203.0.113.5", &good).await;
    assert_eq!(answer.header(header::RETRY_AFTER), "1");
    world.clock.advance(1);
    let answer = report(&world, "203.0.113.5", &good).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn the_short_host_takes_the_report_and_nothing_else_new() {
    let env = [ON[0], ON[1], ("SHORT_URL", "https://s.example")];
    let (world, _ada, id) = launched(&env).await;
    let on = [
        ("host", "s.example"),
        ("user-agent", FIREFOX),
        ("accept", HTML),
    ];
    let token = token_of(&visit(&world, "203.0.113.5", &on).await);
    let body = size(&token, 1280, 720).into_bytes();
    let answer = world
        .client()
        .send(
            Method::POST,
            SCREEN_PATH,
            Some(("text/plain", body.clone())),
            &[("host", "s.example")],
        )
        .await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    visit(&world, "203.0.113.5", &[("host", "s.example")]).await;
    let rows = kept(&world, id, 2).await;
    assert_eq!(rows[1].screen_width, Some(1280));
    // Reading that path, or posting anywhere else, stays not found there.
    for (method, path) in [
        (Method::GET, SCREEN_PATH),
        (Method::POST, "/api/v1/visits/screen/"),
        (Method::POST, "/api/v1/visits"),
        (Method::POST, "/Launch"),
        (Method::POST, "/healthz"),
    ] {
        let answer = world
            .client()
            .send(
                method.clone(),
                path,
                Some(("text/plain", body.clone())),
                &[("host", "s.example")],
            )
            .await;
        problem(&answer, StatusCode::NOT_FOUND);
    }
}

/// A mobile-only link (docs/adr/0021-mobile-only-links.md) shows a desktop
/// its QR page, which is no click and keeps no row; a phone that follows
/// it gets the brief page like any browser.
#[tokio::test]
async fn a_mobile_only_link_keeps_rows_of_phones_only() {
    let world = World::with_env(&ON).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let made = create(
        &mut ada,
        mine,
        json!({"slug": "Launch", "target_url": "https://example.com/x", "mobile_only": true}),
    )
    .await;
    let id = made.json()["id"].as_i64().unwrap();
    let vary = "Sec-CH-UA-Mobile, User-Agent";
    // A desktop browser and a program: the QR page, no token, no row.
    for headers in [&browser(FIREFOX)[..], &[("user-agent", "curl/8.5.0")]] {
        let answer = visit(&world, "203.0.113.5", headers).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.header(header::VARY), vary);
        let page = text(&answer);
        assert!(!page.contains("data-t="), "{page}");
        assert!(!page.contains(SCRIPT), "{page}");
        assert!(!page.contains("example.com/x"), "{page}");
    }
    // A phone: the brief page, which varies by device like the redirect.
    let answer = visit(&world, "198.51.100.7", &browser(IPHONE)).await;
    assert_eq!(answer.header(header::CONTENT_SECURITY_POLICY), BRIEF_CSP);
    assert_eq!(answer.header(header::VARY), vary);
    let token = token_of(&answer);
    report(&world, "198.51.100.7", &size(&token, 390, 844)).await;
    // A phone that asks for no page keeps the redirect.
    let answer = visit(&world, "198.51.100.7", &[("user-agent", IPHONE)]).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    assert_eq!(answer.header(header::VARY), vary);
    let rows = kept(&world, id, 2).await;
    assert_eq!(rows[1].device, "phone");
    assert_eq!(rows[1].screen_width, Some(390));
    assert_eq!(addresses(&world).await[0], "198.51.100.7");
    assert_eq!(world.t.db.link(id).await.unwrap().unwrap().clicks, 2);
}

/// Six clicks on `Launch` from the addresses of the test GeoIP database.
async fn six_clicks(world: &World, id: i64) {
    let from_news = [
        ("user-agent", FIREFOX),
        ("accept", HTML),
        ("referer", "https://news.example/a?b=c"),
    ];
    let first = token_of(&visit(world, "203.0.113.5", &from_news).await);
    let again = token_of(&visit(world, "203.0.113.5", &browser(FIREFOX)).await);
    let phone = token_of(&visit(world, "198.51.100.7", &browser(IPHONE)).await);
    // A code that is no country code is dropped; the city is cleaned.
    visit(world, "192.0.2.1", &[("user-agent", FIREFOX)]).await;
    // A record that cannot be read, for a command line client.
    visit(world, "192.0.2.200", &[("user-agent", "curl/8.5.0")]).await;
    // An address the database has no version for.
    visit(world, "[2001:db8::1]", &[("user-agent", FIREFOX)]).await;
    for (token, width, height) in [(first, 1920, 1080), (again, 1920, 1080), (phone, 390, 844)] {
        report(world, "203.0.113.5", &size(&token, width, height)).await;
    }
    // Reports are written after they are answered: waits for the three.
    for _ in 0..500 {
        let sized = rows(world, id).await;
        if sized
            .iter()
            .filter(|row| row.screen_width.is_some())
            .count()
            == 3
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    unreachable!("the screen sizes were never written");
}

#[tokio::test]
async fn the_page_counts_visitors_devices_and_places() {
    for world in World::every_engine(&WITH_PLACES).await {
        counts_visitors_devices_and_places(&world).await;
    }
}

async fn counts_visitors_devices_and_places(world: &World) {
    let (mut ada, id) = launch(world).await;
    six_clicks(world, id).await;
    let answer = get(&mut ada, id, "analytics").await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    let json = answer.json();
    assert_eq!(json["link_id"], id);
    assert_eq!(json["slug"], "Launch");
    assert_eq!(
        (&json["total"], &json["range_clicks"]),
        (&json!(6), &json!(6))
    );
    assert_eq!(json["range_bots"], 1);
    assert_eq!(
        json["referrers"],
        json!([{"host": "news.example", "clicks": 1}])
    );
    assert_eq!(
        json["detail"],
        json!({
            "retention_days": 90,
            "location": true,
            "location_pending": false,
            "location_attribution": null,
            "visitors": 4,
            "devices": [{"name": "desktop", "clicks": 4}, {"name": "phone", "clicks": 1}],
            "systems": [{"name": "Linux", "clicks": 4}, {"name": "iOS", "clicks": 1}],
            "browsers": [{"name": "Firefox", "clicks": 4}, {"name": "Safari", "clicks": 1}],
            "screens": [
                {"width": 1920, "height": 1080, "clicks": 2},
                {"width": 390, "height": 844, "clicks": 1},
            ],
            "countries": [{"name": "IN", "clicks": 2}, {"name": "DE", "clicks": 1}],
            "countries_all": [{"name": "IN", "clicks": 2}, {"name": "DE", "clicks": 1}],
            // Where a city is, to a tenth of a degree, when its record
            // said; never for a single click below.
            "cities": [
                {"city": "Bhubaneswar", "country": "IN", "clicks": 2, "lat": 20.3, "lon": 85.8},
                {"city": "BadTown", "country": "", "clicks": 1},
            ],
        })
    );
    // A range without the clicks has the counters' zeros and no detail
    // rows; the range is the asked one.
    let json = get(&mut ada, id, "analytics?from=2023-11-01&to=2023-11-13")
        .await
        .json();
    assert_eq!(
        (&json["from"], &json["to"]),
        (&json!("2023-11-01"), &json!("2023-11-13"))
    );
    assert_eq!(json["series"].as_array().unwrap().len(), 13);
    assert_eq!(
        (&json["total"], &json["range_clicks"]),
        (&json!(6), &json!(0))
    );
    assert_eq!(json["detail"]["visitors"], 0);
    assert_eq!(json["detail"]["devices"], json!([]));
    assert_eq!(json["detail"]["cities"], json!([]));
    let json = get(&mut ada, id, "analytics?from=2023-11-14&to=2023-11-14")
        .await
        .json();
    assert_eq!(json["detail"]["visitors"], 4);
    assert_eq!(
        json["series"],
        json!([{"day": "2023-11-14", "clicks": 6, "bots": 1}])
    );

    // The single clicks, newest first, programs too.
    let answer = get(&mut ada, id, "clicks").await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    let json = answer.json();
    assert_eq!(json["next"], Value::Null);
    let items = json["items"].as_array().unwrap();
    assert_eq!(items.len(), 6);
    assert_eq!(
        items[0],
        json!({
            "id": items[0]["id"],
            "at": START,
            "device": "desktop",
            "system": "Linux",
            "browser": "Firefox",
            "referrer_host": "",
            "bot": false,
            "screen_width": null,
            "screen_height": null,
            "country": "",
            "city": "",
        })
    );
    assert_eq!(
        (&items[1]["bot"], &items[1]["device"], &items[1]["system"]),
        (&json!(true), &json!("other"), &json!("Other"))
    );
    assert_eq!(items[1]["country"], "");
    // The rows were kept from these addresses, which no answer holds.
    assert_eq!(addresses(world).await[..2], ["2001:db8::1", "192.0.2.200"]);
    assert_eq!(
        (&items[2]["country"], &items[2]["city"]),
        (&json!(""), &json!("BadTown"))
    );
    assert_eq!(
        (&items[3]["country"], &items[3]["city"]),
        (&json!("DE"), &json!(""))
    );
    assert_eq!(
        (&items[3]["screen_width"], &items[3]["screen_height"]),
        (&json!(390), &json!(844))
    );
    assert_eq!(items[5]["referrer_host"], "news.example");
    assert_eq!(items[5]["city"], "Bhubaneswar");
    assert_eq!(items[5]["screen_width"], 1920);
    assert_eq!(items[5].get("lat"), None);
    assert_eq!(items[5].get("lon"), None);
}

#[tokio::test]
async fn without_a_geoip_database_no_place_is_kept_or_shown() {
    let off = [("ANALYTICS_DETAILED", "true"), ("GEOIP_DOWNLOAD", "false")];
    let (world, mut ada, id) = launched(&off).await;
    visit(&world, "203.0.113.5", &[("user-agent", FIREFOX)]).await;
    let rows = kept(&world, id, 1).await;
    assert_eq!((rows[0].country.as_str(), rows[0].city.as_str()), ("", ""));
    // A row with a place, as one kept while a database was configured.
    world
        .t
        .db
        .execute_raw_for_tests("UPDATE link_visits SET country = 'IN', city = 'Bhubaneswar'")
        .await;
    let json = get(&mut ada, id, "analytics").await.json();
    assert_eq!(json["detail"]["location"], false);
    assert_eq!(json["detail"]["location_pending"], false);
    assert_eq!(json["detail"]["visitors"], 1);
    assert_eq!(json["detail"]["countries"], json!([]));
    assert_eq!(json["detail"]["cities"], json!([]));
}

#[tokio::test]
async fn the_map_gets_every_country_and_the_list_ten() {
    let (world, mut ada, id) = launched(&WITH_PLACES).await;
    // Twelve countries, the first with the most clicks.
    world
        .t
        .db
        .execute_raw_for_tests(
            "INSERT INTO link_visits (link_id, clicked_at, day, ip, country) \
             SELECT (SELECT MAX(id) FROM links), 1700000000, 19675, '', code FROM \
             (SELECT 'AA' AS code UNION ALL SELECT 'AA' UNION ALL SELECT 'AB' \
             UNION ALL SELECT 'AC' UNION ALL SELECT 'AD' UNION ALL SELECT 'AE' \
             UNION ALL SELECT 'AF' UNION ALL SELECT 'AG' UNION ALL SELECT 'AH' \
             UNION ALL SELECT 'AI' UNION ALL SELECT 'AJ' UNION ALL SELECT 'AK' \
             UNION ALL SELECT 'AL') AS codes",
        )
        .await;
    let detail = get(&mut ada, id, "analytics?from=2023-11-14&to=2023-11-14")
        .await
        .json()["detail"]
        .clone();
    let names = |field: &str| -> Vec<String> {
        detail[field]
            .as_array()
            .unwrap()
            .iter()
            .map(|share| share["name"].as_str().unwrap().to_string())
            .collect()
    };
    let all = names("countries_all");
    assert_eq!(all.len(), 12, "{all:?}");
    assert_eq!(all[0], "AA");
    assert_eq!(detail["countries_all"][0]["clicks"], 2);
    assert_eq!(names("countries"), all[..10]);
}

#[tokio::test]
async fn places_wait_for_the_downloaded_database_and_credit_it() {
    let (world, mut ada, id) = launched(&ON).await;
    visit(&world, "203.0.113.5", &[("user-agent", FIREFOX)]).await;
    let rows = kept(&world, id, 1).await;
    assert_eq!(rows[0].city, "");
    // Until the download is in place no place is kept, and the page is
    // told one is coming.
    let detail = get(&mut ada, id, "analytics").await.json()["detail"].clone();
    assert_eq!(
        (
            &detail["location"],
            &detail["location_pending"],
            &detail["location_attribution"]
        ),
        (&json!(false), &json!(true), &Value::Null)
    );
    // A download replaces the database while the server runs.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dbip.mmdb");
    std::fs::write(&path, crate::testkit::dbip_city_database()).unwrap();
    let geo = Geo::open(&path).unwrap();
    assert_eq!(geo.attribution(), Some("db-ip"));
    world.geo().await.replace(geo).await;
    visit(&world, "203.0.113.5", &[("user-agent", FIREFOX)]).await;
    let rows = kept(&world, id, 2).await;
    assert_eq!(rows[0].city, "Bhubaneswar");
    let detail = get(&mut ada, id, "analytics").await.json()["detail"].clone();
    assert_eq!(
        (
            &detail["location"],
            &detail["location_pending"],
            &detail["location_attribution"]
        ),
        (&json!(true), &json!(false), &json!("db-ip"))
    );
    assert_eq!(
        detail["cities"],
        json!([{"city": "Bhubaneswar", "country": "IN", "clicks": 1, "lat": 20.3, "lon": 85.8}])
    );
    // MaxMind's GeoLite2 in its place: the page credits MaxMind instead.
    let path = dir.path().join("geolite2.mmdb");
    std::fs::write(&path, crate::testkit::geolite2_city_database(1_700_000_000)).unwrap();
    world.geo().await.replace(Geo::open(&path).unwrap()).await;
    let detail = get(&mut ada, id, "analytics").await.json()["detail"].clone();
    assert_eq!(detail["location_attribution"], json!("maxmind"));
}

#[tokio::test]
async fn an_address_that_is_none_is_kept_empty() {
    let env = [("ANALYTICS_DETAILED", "true"), ("BEHIND_PROXY", "true")];
    let (world, _ada, id) = launched(&env).await;
    let forwarded = |hops: &'static str| [("user-agent", FIREFOX), ("x-forwarded-for", hops)];
    visit(&world, "10.0.0.1", &forwarded("198.51.100.7, 203.0.113.5")).await;
    visit(
        &world,
        "10.0.0.1",
        &forwarded("203.0.113.5, not-an-address"),
    )
    .await;
    kept(&world, id, 2).await;
    assert_eq!(addresses(&world).await, ["", "203.0.113.5"]);
}

#[tokio::test]
async fn ranges_are_checked() {
    let (_world, mut ada, id) = launched(&ON).await;
    let date = "Write the date as YYYY-MM-DD.";
    for (query, field, message) in [
        ("?from=yesterday", "from", date),
        ("?to=2023-13-01", "to", date),
        ("?to=2023-11-14T00:00", "to", date),
        ("?from=2023-11-1", "from", date),
        ("?from=", "from", date),
        (
            "?from=2023-11-15&to=2023-11-14",
            "from",
            "Choose a start on or before the end.",
        ),
        (
            "?from=2023-11-15",
            "from",
            "Choose a start on or before the end.",
        ),
        (
            "?from=2022-11-13&to=2023-11-14",
            "from",
            "Choose at most 366 days.",
        ),
    ] {
        for what in ["analytics", "clicks", "clicks.csv"] {
            let answer = get(&mut ada, id, &format!("{what}{query}")).await;
            let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(json["errors"][field], message, "{what}{query}");
        }
    }
    // 366 days are fine, a day alone is, and so is a range yet to come.
    for (query, days, from, to) in [
        (
            "?from=2022-11-14&to=2023-11-14",
            366,
            "2022-11-14",
            "2023-11-14",
        ),
        ("?from=2023-11-14", 1, "2023-11-14", "2023-11-14"),
        ("?to=2023-12-31", 30, "2023-12-02", "2023-12-31"),
        (
            "?from=2024-02-28&to=2024-03-01",
            3,
            "2024-02-28",
            "2024-03-01",
        ),
        ("", 30, "2023-10-16", "2023-11-14"),
    ] {
        let answer = get(&mut ada, id, &format!("analytics{query}")).await;
        assert_eq!(answer.status, StatusCode::OK, "{query}");
        let json = answer.json();
        assert_eq!(json["series"].as_array().unwrap().len(), days, "{query}");
        assert_eq!((&json["from"], &json["to"]), (&json!(from), &json!(to)));
    }
}

#[tokio::test]
async fn clicks_are_paged() {
    let (world, mut ada, id) = launched(&ON).await;
    // 201 clicks, a second apart, written in one statement.
    world
        .t
        .db
        .execute_raw_for_tests(
            "INSERT INTO link_visits (link_id, clicked_at, day, ip) \
             WITH RECURSIVE numbers (n) AS \
             (SELECT 1 UNION ALL SELECT n + 1 FROM numbers WHERE n < 201) \
             SELECT (SELECT MAX(id) FROM links), 1700000000 + n, 19675, '203.0.113.5' \
             FROM numbers",
        )
        .await;
    let all = rows(&world, id).await;
    assert_eq!(all.len(), 201);
    let ids = |json: &Value| -> Vec<i64> {
        json["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_i64().unwrap())
            .collect()
    };
    let expected = |range: std::ops::Range<usize>| -> Vec<i64> {
        all[range].iter().map(|row| row.id).collect()
    };
    // 50 by default, with where the next page starts.
    let json = get(&mut ada, id, "clicks").await.json();
    assert_eq!(ids(&json), expected(0..50));
    assert_eq!(json["next"], all[49].id);
    let next = format!("clicks?before={}&limit=3", all[49].id);
    let json = get(&mut ada, id, &next).await.json();
    assert_eq!(ids(&json), expected(50..53));
    assert_eq!(json["next"], all[52].id);
    // At least one, at most 200.
    for (query, shown) in [
        ("limit=0", 1),
        ("limit=-5", 1),
        ("limit=200", 200),
        ("limit=9999", 200),
    ] {
        let json = get(&mut ada, id, &format!("clicks?{query}")).await.json();
        assert_eq!(ids(&json), expected(0..shown), "{query}");
        assert_eq!(json["next"], all[shown - 1].id, "{query}");
    }
    // The last page has no next: exactly full, and less than full.
    let last = format!("clicks?before={}&limit=1", all[199].id);
    let json = get(&mut ada, id, &last).await.json();
    assert_eq!(
        (ids(&json), &json["next"]),
        (expected(200..201), &Value::Null)
    );
    let last = format!("clicks?before={}&limit=5", all[198].id);
    let json = get(&mut ada, id, &last).await.json();
    assert_eq!(
        (ids(&json), &json["next"]),
        (expected(199..201), &Value::Null)
    );
    let json = get(&mut ada, id, "clicks?before=1").await.json();
    assert_eq!(json, json!({"items": [], "next": null}));
    // Only the asked days.
    let json = get(&mut ada, id, "clicks?to=2023-11-13").await.json();
    assert_eq!(json, json!({"items": [], "next": null}));
    assert_eq!(
        get(&mut ada, id, "clicks?limit=x").await.status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn clicks_are_exported_as_csv() {
    let (world, mut ada, id) = launched(&WITH_PLACES).await;
    six_clicks(&world, id).await;
    // A referrer host cannot hold a formula or a comma (it is a validated
    // host), so rows as an older version or a hand could have left them: a
    // city a spreadsheet would run, and one with a comma.
    visit(&world, "203.0.113.5", &[("user-agent", "curl/8.5.0")]).await;
    visit(&world, "203.0.113.5", &[("user-agent", "curl/8.5.0")]).await;
    kept(&world, id, 8).await;
    let db = &world.t.db;
    db.execute_raw_for_tests(
        "UPDATE link_visits SET city = 'Frankfurt, Main' \
         WHERE id = (SELECT MAX(id) FROM link_visits)",
    )
    .await;
    db.execute_raw_for_tests(
        "UPDATE link_visits SET city = '=HYPERLINK(\"x\")' \
         WHERE id = (SELECT MAX(id) - 1 FROM link_visits)",
    )
    .await;
    let answer = get(&mut ada, id, "clicks.csv").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        answer.header(header::CONTENT_TYPE),
        "text/csv; charset=utf-8"
    );
    assert_eq!(
        answer.header(header::CONTENT_DISPOSITION),
        "attachment; filename=\"clicks.csv\""
    );
    assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
    let file = text(&answer);
    let lines: Vec<&str> = file.split("\r\n").collect();
    assert_eq!(lines.len(), 10, "{file}");
    assert_eq!(
        lines[0],
        "\u{feff}time,device,system,browser,referrer,bot,screen_width,screen_height,country,city"
    );
    assert_eq!(
        lines[1],
        "2023-11-14T22:13:20Z,other,Other,Other,,true,,,IN,\"Frankfurt, Main\""
    );
    assert_eq!(
        lines[2],
        "2023-11-14T22:13:20Z,other,Other,Other,,true,,,IN,\"'=HYPERLINK(\"\"x\"\")\""
    );
    assert_eq!(lines[4], "2023-11-14T22:13:20Z,other,Other,Other,,true,,,,");
    assert_eq!(
        lines[8],
        "2023-11-14T22:13:20Z,desktop,Linux,Firefox,news.example,false,1920,1080,IN,Bhubaneswar"
    );
    assert_eq!(lines[9], "");
    // Only the asked days.
    let file = text(&get(&mut ada, id, "clicks.csv?to=2023-11-13").await);
    assert_eq!(file.split("\r\n").count(), 2, "{file}");
    // Each export is in the audit log, with who asked.
    let (mut admin, _) = world.signed_in("admin@example.com", Role::Admin).await;
    let audit = admin.call(Method::GET, "/api/v1/audit", None).await.json();
    let exports: Vec<&Value> = audit["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["action"] == "link.clicks_exported")
        .collect();
    assert_eq!(exports.len(), 2, "{audit}");
    assert_eq!(exports[0]["target"], format!("link:{id}"));
    // In the link's workspace, so its Owners and Admins see it too.
    assert_eq!(
        world
            .t
            .db
            .text_for_tests(
                "SELECT CAST(workspace_id AS TEXT) || ' ' || detail FROM audit_events \
                 WHERE action = 'link.clicks_exported' ORDER BY id LIMIT 1"
            )
            .await,
        Some(format!("{} Launch", personal(&mut ada).await))
    );
    assert_eq!(exports[0]["created_by_email"], "ada@example.com");
}

#[tokio::test]
async fn only_members_see_the_clicks() {
    let world = World::with_env(&ON).await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut bob, bob_user) = world.signed_in("bob@example.com", Role::Member).await;
    let (mut eve, _) = world.signed_in("eve@example.com", Role::Admin).await;
    let (mut mallory, _) = world.signed_in("mallory@example.com", Role::Member).await;
    let org = organization(&world, &[(&ada_user, "owner"), (&bob_user, "viewer")]).await;
    let id = link(&mut ada, org, "Launch").await;
    visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    kept(&world, id, 1).await;
    for what in ["analytics", "clicks", "clicks.csv"] {
        // Every member, a viewer too.
        for client in [&mut ada, &mut bob] {
            let answer = get(client, id, what).await;
            assert_eq!(answer.status, StatusCode::OK, "{what}");
            assert!(text(&answer).contains("Firefox"), "{what}");
        }
        // Nobody else: a site admin and another user get `404` as for a
        // link that is not there, and a visitor is not signed in.
        for client in [&mut eve, &mut mallory] {
            let answer = get(client, id, what).await;
            problem(&answer, StatusCode::NOT_FOUND);
            assert!(!text(&answer).contains("203.0.113.5"));
        }
        problem(&get(&mut ada, id + 100, what).await, StatusCode::NOT_FOUND);
        problem(
            &get(&mut world.client(), id, what).await,
            StatusCode::UNAUTHORIZED,
        );
    }
    // A deleted link keeps its page until the rows reach their end.
    let path = format!("/api/v1/links/{id}");
    assert_eq!(
        ada.call(Method::DELETE, &path, None).await.status,
        StatusCode::NO_CONTENT
    );
    let json = get(&mut bob, id, "analytics").await.json();
    assert_eq!(
        (&json["deleted"], &json["detail"]["visitors"]),
        (&json!(true), &json!(1))
    );
    assert_eq!(
        get(&mut bob, id, "clicks").await.json()["items"][0]["browser"],
        "Firefox"
    );
    problem(&get(&mut eve, id, "clicks").await, StatusCode::NOT_FOUND);
}

/// What no answer may hold: the addresses and user agents of the clicks
/// below, whole or in part, and a field that would carry one.
const NEVER_ANSWERED: [&str; 12] = [
    "203.0.113",
    "198.51.100",
    "2001:db8",
    "Mozilla",
    "Gecko",
    "AppleWebKit",
    "curl",
    "PrivateAgent",
    "\"ip\"",
    "user_agent",
    "address",
    "agent",
];

#[tokio::test]
async fn no_role_is_answered_an_address_or_a_user_agent() {
    for world in World::every_engine(&WITH_PLACES).await {
        nobody_is_answered_an_address_or_a_user_agent(&world).await;
    }
}

async fn nobody_is_answered_an_address_or_a_user_agent(world: &World) {
    let (mut owner, owner_user) = world.signed_in("owner@example.com", Role::Member).await;
    let (admin, admin_user) = world.signed_in("admin@example.com", Role::Member).await;
    let (member, member_user) = world.signed_in("member@example.com", Role::Member).await;
    let (viewer, viewer_user) = world.signed_in("viewer@example.com", Role::Member).await;
    // A site admin who is a member, and one who is not.
    let (site_admin, site_user) = world.signed_in("site@example.com", Role::Admin).await;
    let (mut outsider, _) = world.signed_in("root@example.com", Role::Admin).await;
    let org = organization(
        world,
        &[
            (&owner_user, "owner"),
            (&admin_user, "admin"),
            (&member_user, "member"),
            (&viewer_user, "viewer"),
            (&site_user, "owner"),
        ],
    )
    .await;
    let id = link(&mut owner, org, "Launch").await;
    visit(world, "203.0.113.5", &browser(FIREFOX)).await;
    visit(world, "198.51.100.7", &browser(IPHONE)).await;
    visit(world, "[2001:db8::1]", &[("user-agent", "curl/8.5.0")]).await;
    let private = [("user-agent", "PrivateAgent/9.9 (build 42)")];
    visit(world, "203.0.113.5", &private).await;
    kept(world, id, 4).await;
    // The rows do hold them: the answers below leave them out.
    assert_eq!(
        addresses(world).await,
        ["203.0.113.5", "2001:db8::1", "198.51.100.7", "203.0.113.5"]
    );
    let agents = "SELECT user_agent FROM link_visits ORDER BY id";
    assert_eq!(
        world.t.db.texts_for_tests(agents).await,
        [FIREFOX, IPHONE, "curl/8.5.0", "PrivateAgent/9.9 (build 42)"]
    );
    let roles = [
        ("owner", owner),
        ("admin", admin),
        ("member", member),
        ("viewer", viewer),
        ("site admin", site_admin),
    ];
    for (role, mut client) in roles {
        for what in [
            "analytics",
            "clicks",
            "clicks?limit=1",
            "clicks.csv",
            "stats",
        ] {
            let answer = get(&mut client, id, what).await;
            assert_eq!(answer.status, StatusCode::OK, "{role} {what}");
            let body = text(&answer);
            // The answer is the real one: it names the range or a place.
            assert!(
                body.contains("2023-11-14") || body.contains("Bhubaneswar"),
                "{role} {what}: {body}"
            );
            for never in NEVER_ANSWERED {
                assert!(!body.contains(never), "{role} {what} has {never}: {body}");
            }
        }
        // The workspace's dashboard counts its visitors from them too.
        let path = format!("/api/v1/workspaces/{org}/summary");
        let answer = client.call(Method::GET, &path, None).await;
        assert_eq!(answer.status, StatusCode::OK, "{role} summary");
        let body = text(&answer);
        assert!(body.contains("\"visitors\":3"), "{role}: {body}");
        for never in NEVER_ANSWERED {
            assert!(!body.contains(never), "{role} summary has {never}: {body}");
        }
    }
    // A site admin without membership gets nothing at all.
    for what in ["analytics", "clicks", "clicks.csv"] {
        let answer = get(&mut outsider, id, what).await;
        let body = text(&answer);
        problem(&answer, StatusCode::NOT_FOUND);
        for never in NEVER_ANSWERED {
            assert!(!body.contains(never), "outsider {what} has {never}: {body}");
        }
    }
}

#[tokio::test]
async fn addresses_never_reach_the_log() {
    capture_logs();
    let (world, mut ada, id) = launched(&WITH_PLACES).await;
    let token = token_of(&visit(&world, "203.0.113.5", &browser(FIREFOX)).await);
    report(&world, "203.0.113.5", &size(&token, 1920, 1080)).await;
    report(&world, "203.0.113.5", "junk").await;
    kept(&world, id, 1).await;
    for what in ["analytics", "clicks", "clicks.csv"] {
        assert_eq!(get(&mut ada, id, what).await.status, StatusCode::OK);
    }
    assert_eq!(world.app.sweep_visits().await, Ok((0, 0)));
    let lines = logged();
    assert!(
        lines.iter().any(|line| line.contains("clicks exported")),
        "{lines:?}"
    );
    for line in &lines {
        assert!(!line.contains("203.0.113"), "{line}");
        assert!(!line.contains("Firefox"), "{line}");
        assert!(!line.contains(&token), "{line}");
    }
}

#[tokio::test]
async fn old_rows_are_deleted_and_the_counters_stay() {
    let env = [
        ("ANALYTICS_DETAILED", "true"),
        ("ANALYTICS_RETENTION_DAYS", "2"),
    ];
    let (world, mut ada, id) = launched(&env).await;
    visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    world.clock.advance(1);
    visit(&world, "198.51.100.7", &browser(FIREFOX)).await;
    kept(&world, id, 2).await;
    // Two days to the second: nothing is older than that yet.
    // The identifiers are kept as long as the rows, at most: they go with
    // them.
    world.clock.advance(2 * DAY - 1);
    assert_eq!(world.app.sweep_visits().await, Ok((0, 0)));
    // A second later the first click is, and a second after that both.
    world.clock.advance(1);
    assert_eq!(world.app.sweep_visits().await, Ok((1, 0)));
    let left = rows(&world, id).await;
    assert_eq!(left.len(), 1);
    assert_eq!(addresses(&world).await, ["198.51.100.7"]);
    world.clock.advance(1);
    assert_eq!(world.app.sweep_visits().await, Ok((1, 0)));
    assert_eq!(world.app.sweep_visits().await, Ok((0, 0)));
    assert_eq!(rows(&world, id).await, []);
    // The totals of ADR 0013 are kept for good.
    let json = get(&mut ada, id, "analytics?from=2023-11-14").await.json();
    assert_eq!(
        (&json["total"], &json["range_clicks"]),
        (&json!(2), &json!(2))
    );
    assert_eq!(json["detail"]["visitors"], 0);
    assert_eq!(json["detail"]["retention_days"], 2);
}

#[tokio::test]
async fn rows_kept_before_it_was_turned_off_still_reach_their_end() {
    let (world, _ada, id) = launched(&[]).await;
    world
        .t
        .db
        .execute_raw_for_tests(
            "INSERT INTO link_visits (link_id, clicked_at, day, ip) \
             SELECT id, 1700000000, 19675, '203.0.113.5' FROM links",
        )
        .await;
    // The defaults: the address goes after 30 days, the row after 90.
    world.clock.advance(90 * DAY);
    assert_eq!(world.app.sweep_visits().await, Ok((0, 1)));
    assert_eq!(addresses(&world).await, [""]);
    world.clock.advance(1);
    assert_eq!(world.app.sweep_visits().await, Ok((1, 0)));
    assert_eq!(rows(&world, id).await, []);
    // A failing database is reported to the caller.
    world.t.db.close().await;
    assert!(world.app.sweep_visits().await.is_err());
}

pub(super) async fn lost(world: &World, expected: u64) {
    let bearer = format!("Bearer {TOKEN}");
    let mut scraper = world.client();
    for _ in 0..500 {
        let answer = scraper
            .call_with(Method::GET, "/metrics", None, &[("authorization", &bearer)])
            .await;
        if text(&answer).contains(&format!("hywarp_clicks_lost_total {expected}\n")) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    unreachable!("never {expected} lost clicks");
}

#[tokio::test]
async fn a_row_that_cannot_be_written_does_not_fail_the_answer() {
    let env = [ON[0], ON[1], ("METRICS_TOKEN", TOKEN)];
    let (world, _ada, id) = launched(&env).await;
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE link_visits RENAME TO link_visits_away")
        .await;
    // The page is answered and the click counted; its row is lost.
    let answer = visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    let token = token_of(&answer);
    lost(&world, 1).await;
    assert_eq!(world.t.db.link(id).await.unwrap().unwrap().clicks, 1);
    // So is a report that cannot be written; its answer is the same.
    let answer = report(&world, "203.0.113.5", &size(&token, 800, 600)).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    lost(&world, 2).await;
    // The worker goes on.
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE link_visits_away RENAME TO link_visits")
        .await;
    visit(&world, "203.0.113.5", &browser(FIREFOX)).await;
    kept(&world, id, 1).await;
}

#[tokio::test]
async fn the_api_reports_faults() {
    // Each value of the wrong type fails one more query of the page, from
    // its last to its first; SQLite keeps what it is given.
    let (world, mut ada, id) = launched(&WITH_PLACES).await;
    let token = token_of(&visit(&world, "203.0.113.5", &browser(FIREFOX)).await);
    report(&world, "203.0.113.5", &size(&token, 800, 600)).await;
    visit(&world, "203.0.113.5", &[]).await;
    kept(&world, id, 2).await;
    assert_eq!(get(&mut ada, id, "analytics").await.status, StatusCode::OK);
    for fault in [
        "UPDATE link_visits SET city = x'00ff'",
        "UPDATE link_visits SET country = x'00ff'",
        "UPDATE link_visits SET screen_width = 'wide'",
        "UPDATE link_visits SET browser = x'00ff'",
        "UPDATE link_visits SET os = x'00ff'",
        "UPDATE link_visits SET device = x'00ff'",
        "ALTER TABLE link_visits RENAME TO link_visits_away",
    ] {
        world.t.db.execute_raw_for_tests(fault).await;
        problem(
            &get(&mut ada, id, "analytics").await,
            StatusCode::INTERNAL_SERVER_ERROR,
        );
    }
    for what in ["clicks", "clicks.csv"] {
        problem(
            &get(&mut ada, id, what).await,
            StatusCode::INTERNAL_SERVER_ERROR,
        );
    }
    // The counters fail before any of it, and so does reading the link or
    // the membership.
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE link_visits_away RENAME TO link_visits")
        .await;
    // With a view in the counters' place the link can be read, and
    // counting its days fails.
    for fault in [
        "ALTER TABLE link_clicks RENAME TO link_clicks_away",
        "CREATE VIEW link_clicks AS SELECT 0 AS link_id, 0 AS clicks WHERE 0",
    ] {
        world.t.db.execute_raw_for_tests(fault).await;
        problem(
            &get(&mut ada, id, "analytics").await,
            StatusCode::INTERNAL_SERVER_ERROR,
        );
    }
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE workspace_members RENAME TO workspace_members_away")
        .await;
    for what in ["analytics", "clicks", "clicks.csv"] {
        let status = get(&mut ada, id, what).await.status;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{what}");
    }
}

#[test]
fn the_geoip_database_is_read_with_care() {
    let dir = tempfile::tempdir().unwrap();
    let path = crate::testkit::write_city_database(dir.path());
    let geo = Geo::open(&path).unwrap();
    assert_eq!(geo.kind(), "Test-City");
    assert_eq!(format!("{geo:?}"), "Geo");
    let place = |ip: &str| geo.place(ip.parse().unwrap());
    let at = |country: &str, city: &str| Place {
        country: country.into(),
        city: city.into(),
        ..Place::default()
    };
    // A position is kept to a tenth of a degree.
    let bhubaneswar = Place {
        lat_tenths: Some(203),
        lon_tenths: Some(858),
        ..at("IN", "Bhubaneswar")
    };
    assert_eq!(place("203.0.113.5"), bhubaneswar);
    assert_eq!(place("203.0.113.255"), bhubaneswar);
    assert_eq!(geo.attribution(), None);
    // A code in lower case, and no city.
    assert_eq!(place("198.51.100.7"), at("DE", ""));
    // A code that is none, and a name with a control character and spaces.
    assert_eq!(place("192.0.2.1"), at("", "BadTown"));
    // A record that is no map, an address outside every network, and an
    // IPv6 address in a database of IPv4 networks.
    assert_eq!(place("192.0.2.200"), Place::default());
    assert_eq!(place("203.0.114.1"), Place::default());
    assert_eq!(place("10.0.0.1"), Place::default());
    assert_eq!(place("2001:db8::1"), Place::default());

    // A file that is missing, and one that is no database.
    let missing = dir.path().join("none.mmdb");
    let err = Geo::open(&missing).unwrap_err();
    assert!(
        err.starts_with(&format!(
            "GEOIP_DATABASE: {} cannot be read as an MMDB database: ",
            missing.display()
        )),
        "{err}"
    );
    assert!(err.ends_with('.'), "{err}");
    let junk = dir.path().join("junk.mmdb");
    std::fs::write(&junk, b"not a database").unwrap();
    assert!(Geo::open(&junk).is_err());

    // The configuration names it, or not.
    let env = |pairs: &[(&str, &str)]| -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    };
    let load = |pairs: &[(&str, &str)]| {
        hywarp_config::load(dir.path(), &env(pairs))
            .unwrap()
            .unwrap()
    };
    let off = load(&[("DATABASE_URL", "sqlite://a.db")]);
    assert!(Geo::configured(&off).unwrap().is_none());
    let on = |file: &'static str| {
        load(&[
            ("DATABASE_URL", "sqlite://a.db"),
            ("ANALYTICS_DETAILED", "true"),
            ("GEOIP_DATABASE", file),
        ])
    };
    assert!(Geo::configured(&on("city.mmdb")).unwrap().is_some());
    assert!(Geo::configured(&on("junk.mmdb")).is_err());
}

#[test]
fn places_are_cleaned() {
    use crate::geo::{CITY_MAX, city_name, country_code};
    for (code, kept) in [
        ("IN", "IN"),
        ("de", "DE"),
        ("", ""),
        ("I", ""),
        ("IND", ""),
        ("1N", ""),
        ("É", ""),
        ("I ", ""),
    ] {
        assert_eq!(country_code(code), kept, "{code:?}");
    }
    assert_eq!(city_name("  São\tPaulo\u{0}\r\n "), "SãoPaulo");
    assert_eq!(city_name(""), "");
    let long = "é".repeat(CITY_MAX + 5);
    assert_eq!(city_name(&long).chars().count(), CITY_MAX);
    assert_eq!(city_name(&"é".repeat(CITY_MAX)).chars().count(), CITY_MAX);
}

#[test]
fn positions_are_rounded_to_a_tenth_of_a_degree() {
    use crate::geo::tenths;
    for (lat, lon, kept) in [
        (Some(20.2961), Some(85.8245), (Some(203), Some(858))),
        (Some(-33.8688), Some(151.2093), (Some(-339), Some(1512))),
        (Some(0.04), Some(-0.05), (Some(0), Some(-1))),
        (Some(90.0), Some(-180.0), (Some(900), Some(-1800))),
        (Some(-90.0), Some(180.0), (Some(-900), Some(1800))),
        // One coordinate alone, or out of range, is no position.
        (Some(20.0), None, (None, None)),
        (None, Some(85.0), (None, None)),
        (Some(90.1), Some(0.0), (None, None)),
        (Some(-90.1), Some(0.0), (None, None)),
        (Some(0.0), Some(180.1), (None, None)),
        (Some(0.0), Some(-180.1), (None, None)),
        (Some(f64::NAN), Some(0.0), (None, None)),
    ] {
        assert_eq!(tenths(lat, lon), kept, "{lat:?} {lon:?}");
    }
}
