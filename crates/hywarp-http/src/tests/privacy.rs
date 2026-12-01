// SPDX-License-Identifier: AGPL-3.0-or-later

//! The privacy safeguards of detailed analytics
//! (docs/adr/0022-detailed-analytics.md, amended 2026-12-01): the screen
//! size only from outside Europe, the privacy signals of browsers, the
//! visitor's key of the day, the blanking of old identifiers, and the
//! retention of the audit log (docs/adr/0028-audit-retention.md).

use std::time::Duration;

use hywarp_db::NewEvent;

use super::analytics::{
    DAY, FIREFOX, HTML, ON, TOKEN, addresses, browser, get, kept, launched, lost, rows,
    stored_token, token_of, visit,
};
use super::*;
use crate::geo::{SCREEN_CONSENT_COUNTRIES, screen_allowed_from};

/// Detailed analytics with the fixture GeoIP database, and the default
/// rule for the screen size.
const PLACES: [(&str, &str); 2] = [
    ("ANALYTICS_DETAILED", "true"),
    ("GEOIP_DATABASE", "city.mmdb"),
];
/// India, Germany, a record whose country is no code, and an address the
/// database does not know.
const INDIA: &str = "203.0.113.5";
const GERMANY: &str = "198.51.100.7";
const NO_CODE: &str = "192.0.2.1";
const UNKNOWN: &str = "100.64.0.1";

#[test]
fn the_countries_without_a_screen_size_are_the_eea_the_uk_and_switzerland() {
    let eu = [
        "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GR", "HR", "HU", "IE",
        "IT", "LT", "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK",
    ];
    assert_eq!(eu.len(), 27);
    let parts_of_the_eu = ["AX", "GF", "GP", "MF", "MQ", "RE", "YT"];
    let rest_of_the_eea = ["IS", "LI", "NO", "SJ"];
    let uk_and_switzerland = ["GB", "CH", "GG", "GI", "IM", "JE"];
    let mut expected: Vec<&str> = [
        &eu[..],
        &parts_of_the_eu,
        &rest_of_the_eea,
        &uk_and_switzerland,
    ]
    .concat();
    expected.sort_unstable();
    let mut listed = SCREEN_CONSENT_COUNTRIES.to_vec();
    listed.sort_unstable();
    assert_eq!(listed, expected);
    listed.dedup();
    assert_eq!(listed.len(), SCREEN_CONSENT_COUNTRIES.len(), "listed twice");
    for code in SCREEN_CONSENT_COUNTRIES {
        assert!(
            code.len() == 2 && code.chars().all(|c| c.is_ascii_uppercase()),
            "{code}"
        );
        assert!(!screen_allowed_from(code), "{code}");
    }
    for elsewhere in ["IN", "US", "BR", "JP", "TR", "UA", "RS", "AD", "MC"] {
        assert!(screen_allowed_from(elsewhere), "{elsewhere}");
    }
    // An unknown place counts as Europe.
    assert!(!screen_allowed_from(""));
}

#[test]
fn the_country_alone_is_read_as_the_place_would_be() {
    let dir = tempfile::tempdir().unwrap();
    let geo = Geo::open(&crate::testkit::write_city_database(dir.path())).unwrap();
    for (ip, country) in [
        (INDIA, "IN"),
        (GERMANY, "DE"),
        (NO_CODE, ""),
        ("192.0.2.200", ""),
        (UNKNOWN, ""),
        ("2001:db8::1", ""),
    ] {
        let ip = ip.parse().unwrap();
        assert_eq!(geo.country(ip), country, "{ip}");
        assert_eq!(geo.country(ip), geo.place(ip).country, "{ip}");
    }
}

#[tokio::test]
async fn the_screen_size_is_asked_only_outside_europe() {
    let (world, mut ada, id) = launched(&PLACES).await;
    // India is outside: the brief page.
    let answer = visit(&world, INDIA, &browser(FIREFOX)).await;
    assert!(!token_of(&answer).is_empty());
    // Germany, a record without a code, and an unknown address: the
    // redirect, and a row without a token, so never a screen size.
    for from in [GERMANY, NO_CODE, UNKNOWN] {
        let answer = visit(&world, from, &browser(FIREFOX)).await;
        assert_eq!(answer.status, StatusCode::FOUND, "{from}");
        assert_eq!(answer.header(header::LOCATION), "https://example.com/x");
    }
    let rows = kept(&world, id, 4).await;
    assert_eq!(stored_token(&world).await, None);
    let countries: Vec<&str> = rows.iter().map(|row| row.country.as_str()).collect();
    assert_eq!(countries, ["", "", "DE", "IN"]);
    assert!(rows.iter().all(|row| row.browser == "Firefox"));
    let json = get(&mut ada, id, "analytics").await.json();
    assert_eq!(json["detail"]["visitors"], 4);
}

#[tokio::test]
async fn behind_a_proxy_the_forwarded_address_decides() {
    let env = [PLACES[0], PLACES[1], ("BEHIND_PROXY", "true")];
    let (world, _ada, id) = launched(&env).await;
    let from = |hop: &'static str| {
        [
            ("user-agent", FIREFOX),
            ("accept", HTML),
            ("x-forwarded-for", hop),
        ]
    };
    let germany = visit(&world, INDIA, &from(GERMANY)).await;
    assert_eq!(germany.status, StatusCode::FOUND);
    let india = visit(&world, GERMANY, &from(INDIA)).await;
    assert!(!token_of(&india).is_empty());
    // A forwarded value that is no address is no place.
    let none = visit(&world, INDIA, &from("not-an-address")).await;
    assert_eq!(none.status, StatusCode::FOUND);
    kept(&world, id, 3).await;
}

#[tokio::test]
async fn without_a_geoip_database_nobody_is_asked() {
    // No database configured, and none downloaded yet: every place is
    // unknown.
    for env in [
        &[("ANALYTICS_DETAILED", "true"), ("GEOIP_DOWNLOAD", "false")][..],
        &[("ANALYTICS_DETAILED", "true")],
    ] {
        let (world, _ada, id) = launched(env).await;
        let answer = visit(&world, INDIA, &browser(FIREFOX)).await;
        assert_eq!(answer.status, StatusCode::FOUND, "{env:?}");
        kept(&world, id, 1).await;
    }
}

#[tokio::test]
async fn the_screen_rule_can_be_everywhere_or_never() {
    let everywhere = [PLACES[0], PLACES[1], ("ANALYTICS_SCREEN", "everywhere")];
    let (world, _ada, _id) = launched(&everywhere).await;
    for from in [GERMANY, UNKNOWN] {
        let answer = visit(&world, from, &browser(FIREFOX)).await;
        assert!(!token_of(&answer).is_empty(), "{from}");
    }
    let never = [PLACES[0], PLACES[1], ("ANALYTICS_SCREEN", "never")];
    let (world, _ada, id) = launched(&never).await;
    let answer = visit(&world, INDIA, &browser(FIREFOX)).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    let rows = kept(&world, id, 1).await;
    assert_eq!(rows[0].country, "IN");
    assert_eq!(stored_token(&world).await, None);
}

/// Waits until the link has `clicks` in its counters.
async fn counted(world: &World, id: i64, clicks: i64) {
    for _ in 0..500 {
        if world.t.db.link(id).await.unwrap().unwrap().clicks == clicks {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    unreachable!("link {id} never had {clicks} clicks");
}

#[tokio::test]
async fn a_privacy_signal_is_counted_and_nothing_more() {
    let (world, mut ada, id) = launched(&ON).await;
    let signal = |name: &'static str, value: &'static str| {
        [("user-agent", FIREFOX), ("accept", HTML), (name, value)]
    };
    for headers in [
        signal("sec-gpc", "1"),
        signal("dnt", "1"),
        signal("Sec-GPC", " 1 "),
        // A program with the signal keeps no row either.
        [
            ("user-agent", "curl/8.5.0"),
            ("accept", "*/*"),
            ("dnt", "1"),
        ],
    ] {
        let answer = visit(&world, INDIA, &headers).await;
        assert_eq!(answer.status, StatusCode::FOUND, "{headers:?}");
        assert_eq!(answer.header(header::LOCATION), "https://example.com/x");
    }
    counted(&world, id, 4).await;
    // Values other than 1 are no signal: the page, and a row. The queue
    // keeps its order, so once this row is there the four clicks before
    // it were recorded with none.
    for headers in [signal("sec-gpc", "0"), signal("dnt", "yes")] {
        let answer = visit(&world, INDIA, &headers).await;
        assert!(!token_of(&answer).is_empty(), "{headers:?}");
    }
    kept(&world, id, 2).await;
    counted(&world, id, 6).await;
    assert_eq!(addresses(&world).await, [INDIA, INDIA]);
    // The counters hold every click; the rows only those without one.
    let json = get(&mut ada, id, "analytics").await.json();
    assert_eq!(json["range_clicks"], 6);
    assert_eq!(json["detail"]["visitors"], 1);
}

#[tokio::test]
async fn a_privacy_signal_can_be_ignored() {
    let env = [ON[0], ON[1], ("ANALYTICS_HONOUR_GPC", "false")];
    let (world, _ada, id) = launched(&env).await;
    let headers = [
        ("user-agent", FIREFOX),
        ("accept", HTML),
        ("sec-gpc", "1"),
        ("dnt", "1"),
    ];
    let answer = visit(&world, INDIA, &headers).await;
    assert!(!token_of(&answer).is_empty());
    kept(&world, id, 1).await;
}

#[tokio::test]
async fn with_detailed_analytics_off_a_signal_changes_nothing() {
    let (world, _ada, id) = launched(&[]).await;
    let answer = visit(&world, INDIA, &[("user-agent", FIREFOX), ("sec-gpc", "1")]).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    counted(&world, id, 1).await;
}

/// The stored visitor keys, oldest first.
async fn keys(world: &World) -> Vec<String> {
    world
        .t
        .db
        .texts_for_tests("SELECT visitor FROM link_visits ORDER BY id")
        .await
}

/// The stored secrets of the days, by day.
async fn salts(world: &World) -> Vec<String> {
    world
        .t
        .db
        .texts_for_tests("SELECT salt FROM visitor_salts ORDER BY day")
        .await
}

#[tokio::test]
async fn a_visitor_has_one_key_a_day() {
    let (world, mut ada, id) = launched(&ON).await;
    let firefox = [("user-agent", FIREFOX)];
    visit(&world, INDIA, &firefox).await;
    visit(&world, INDIA, &firefox).await;
    visit(&world, GERMANY, &firefox).await;
    kept(&world, id, 3).await;
    // The next day the same visitor has another key.
    world.clock.advance(DAY);
    visit(&world, INDIA, &firefox).await;
    kept(&world, id, 4).await;
    let keys = keys(&world).await;
    let salts = salts(&world).await;
    assert_eq!(salts.len(), 2);
    assert_eq!(keys[0], keys[1]);
    assert_ne!(keys[0], keys[2]);
    assert_ne!(keys[0], keys[3]);
    // The key is the SHA-256 of the day's secret, the address and the
    // user agent.
    assert_eq!(
        keys[0],
        crate::click_queue::visitor_key(&salts[0], INDIA, FIREFOX)
    );
    assert_eq!(
        keys[3],
        crate::click_queue::visitor_key(&salts[1], INDIA, FIREFOX)
    );
    assert_eq!(keys[0].len(), 64);
    // Visitors are counted once a day.
    let json = get(&mut ada, id, "analytics?from=2023-11-14&to=2023-11-15")
        .await
        .json();
    assert_eq!(json["detail"]["visitors"], 3);
    // The secret of a day goes once the day after it is over too.
    assert_eq!(world.app.sweep_visits().await, Ok((0, 0)));
    assert_eq!(self::salts(&world).await, salts);
    world.clock.advance(DAY);
    world.app.sweep_visits().await.unwrap();
    assert_eq!(self::salts(&world).await, [salts[1].clone()]);
}

#[tokio::test]
async fn a_secret_that_cannot_be_kept_loses_the_row() {
    let env = [ON[0], ON[1], ("METRICS_TOKEN", TOKEN)];
    let (world, _ada, id) = launched(&env).await;
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE visitor_salts RENAME TO visitor_salts_away")
        .await;
    let answer = visit(&world, INDIA, &[("user-agent", FIREFOX)]).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    lost(&world, 1).await;
    counted(&world, id, 1).await;
    assert_eq!(rows(&world, id).await, []);
}

#[tokio::test]
async fn old_addresses_and_user_agents_are_blanked() {
    let env = [
        ON[0],
        ON[1],
        ("ANALYTICS_RETENTION_DAYS", "3"),
        ("ANALYTICS_IDENTIFIER_DAYS", "1"),
    ];
    let (world, mut ada, id) = launched(&env).await;
    visit(&world, INDIA, &[("user-agent", FIREFOX)]).await;
    kept(&world, id, 1).await;
    let before = rows(&world, id).await;
    world.clock.advance(DAY);
    assert_eq!(world.app.sweep_visits().await, Ok((0, 0)));
    world.clock.advance(1);
    assert_eq!(world.app.sweep_visits().await, Ok((0, 1)));
    assert_eq!(world.app.sweep_visits().await, Ok((0, 0)));
    assert_eq!(addresses(&world).await, [""]);
    let agents = world
        .t
        .db
        .texts_for_tests("SELECT user_agent FROM link_visits")
        .await;
    assert_eq!(agents, [""]);
    // The row, its breakdowns and its visitor stay.
    assert_eq!(rows(&world, id).await, before);
    let json = get(&mut ada, id, "analytics?from=2023-11-14").await.json();
    assert_eq!(json["detail"]["visitors"], 1);
    assert_eq!(
        json["detail"]["browsers"],
        json!([{"name": "Firefox", "clicks": 1}])
    );
    world.clock.advance(2 * DAY);
    assert_eq!(world.app.sweep_visits().await, Ok((1, 0)));
}

/// A trigger that makes one kind of statement on one table fail.
async fn fail(world: &World, sql: &'static str) {
    world.t.db.execute_raw_for_tests(sql).await;
}

#[tokio::test]
async fn a_sweep_that_cannot_blank_or_forget_reports_it() {
    let (world, _ada, id) = launched(&ON).await;
    visit(&world, INDIA, &[("user-agent", FIREFOX)]).await;
    kept(&world, id, 1).await;
    // The identifiers cannot be blanked.
    world.clock.advance(31 * DAY);
    fail(
        &world,
        "CREATE TRIGGER f BEFORE UPDATE ON link_visits BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    assert!(world.app.sweep_visits().await.is_err());
    fail(&world, "DROP TRIGGER f").await;
    // The secrets of the days cannot be deleted.
    fail(
        &world,
        "CREATE TRIGGER f BEFORE DELETE ON visitor_salts BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    assert!(world.app.sweep_visits().await.is_err());
    fail(&world, "DROP TRIGGER f").await;
    assert_eq!(world.app.sweep_visits().await, Ok((0, 0)));
    assert_eq!(salts(&world).await, Vec::<String>::new());
}

/// Records an event from `ip` at `at`, in workspace 7.
async fn event(world: &World, at: i64, ip: &str) {
    world
        .t
        .db
        .record_event(&NewEvent {
            at,
            actor: None,
            token: None,
            action: "user.signed_in",
            target: None,
            ip: Some(ip),
            workspace_id: Some(7),
            detail: None,
        })
        .await
        .unwrap();
}

/// The addresses of the audit log, newest first.
async fn event_ips(world: &World) -> Vec<Option<String>> {
    let (events, _) = world.t.db.list_events(100, 0).await.unwrap();
    events.into_iter().map(|event| event.ip).collect()
}

#[tokio::test]
async fn audit_events_lose_their_address_and_then_go() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        event(&world, START, "203.0.113.1").await;
        event(&world, START + 1, "203.0.113.2").await;
        // The defaults: the address goes after 90 days, the event after 365.
        world.clock.advance(90 * DAY);
        assert_eq!(world.app.sweep_audit().await, Ok((0, 0)), "{which}");
        world.clock.advance(1);
        assert_eq!(world.app.sweep_audit().await, Ok((0, 1)), "{which}");
        assert_eq!(
            event_ips(&world).await,
            [Some("203.0.113.2".to_string()), None],
            "{which}"
        );
        world.clock.advance(275 * DAY);
        assert_eq!(world.app.sweep_audit().await, Ok((1, 1)), "{which}");
        assert_eq!(event_ips(&world).await, [None], "{which}");
        // An organization's activity reads the same table.
        assert_eq!(world.t.db.list_activity(7, 10, 0).await.unwrap().1, 1);
        world.clock.advance(1);
        assert_eq!(world.app.sweep_audit().await, Ok((1, 0)), "{which}");
        assert_eq!(event_ips(&world).await, Vec::<Option<String>>::new());
    }
}

#[tokio::test]
async fn audit_retention_follows_the_settings() {
    let env = [
        ("AUDIT_RETENTION_DAYS", "30"),
        ("AUDIT_IP_RETENTION_DAYS", "1"),
    ];
    let world = World::with_env(&env).await;
    event(&world, START, "203.0.113.1").await;
    world.clock.advance(DAY + 1);
    assert_eq!(world.app.sweep_audit().await, Ok((0, 1)));
    world.clock.advance(29 * DAY);
    assert_eq!(world.app.sweep_audit().await, Ok((1, 0)));
}

#[tokio::test]
async fn an_audit_sweep_that_fails_reports_it() {
    let world = World::new().await;
    event(&world, START, "203.0.113.1").await;
    world.clock.advance(91 * DAY);
    fail(
        &world,
        "CREATE TRIGGER f BEFORE UPDATE ON audit_events BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    assert!(world.app.sweep_audit().await.is_err());
    world.t.db.close().await;
    assert!(world.app.sweep_audit().await.is_err());
}

#[tokio::test]
async fn setup_mode_has_no_audit_log_to_sweep() {
    let home = tempfile::tempdir().unwrap();
    let setup = App::setup(
        home.path().to_path_buf(),
        HashMap::new(),
        "secret".into(),
        Runtime::system(),
    );
    assert!(setup.sweep_audit().await.is_err());
}
