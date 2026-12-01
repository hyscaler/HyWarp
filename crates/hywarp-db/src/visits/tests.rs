// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit;

/// 2023-11-14 22:13:20 UTC.
const NOW: i64 = 1_700_000_000;
const DAY: i64 = 19_675;
const SECONDS: i64 = 86_400;
const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:120.0) Gecko/20100101 Firefox/120.0";

/// A person's click on link 7 with Firefox on a Linux desktop.
fn visit(at: i64, ip: &'static str) -> NewVisit<'static> {
    NewVisit {
        link_id: 7,
        at,
        ip,
        user_agent: FIREFOX,
        device: "desktop",
        os: "Linux",
        browser: "Firefox",
        referrer_host: "",
        bot: false,
        country: "",
        city: "",
        lat_tenths: None,
        lon_tenths: None,
        screen_token: None,
        visitor: "",
    }
}

fn range(from_day: i64, to_day: i64) -> VisitRange {
    VisitRange {
        link_id: 7,
        from_day,
        to_day,
    }
}

fn share(name: &str, clicks: i64) -> Share {
    Share {
        name: name.into(),
        clicks,
    }
}

fn city(city: &str, country: &str, clicks: i64) -> CityClicks {
    CityClicks {
        city: city.into(),
        country: country.into(),
        clicks,
        lat_tenths: None,
        lon_tenths: None,
    }
}

fn screen(width: i64, height: i64, clicks: i64) -> ScreenClicks {
    ScreenClicks {
        width,
        height,
        clicks,
    }
}

async fn keep(db: &Db, visit: NewVisit<'_>) {
    assert!(db.record_visit(&visit).await.unwrap());
}

/// Seven clicks on link 7 over three days, and one on another link.
async fn seed(db: &Db) {
    let phone = NewVisit {
        user_agent: "Mozilla/5.0 (iPhone) Safari/604.1",
        device: "phone",
        os: "iOS",
        browser: "Safari",
        ..visit(NOW, "203.0.113.9")
    };
    for kept in [
        // One of a city's rows knows where it is, as a database of an
        // older month may not have.
        NewVisit {
            country: "IN",
            city: "Bhubaneswar",
            lat_tenths: Some(203),
            lon_tenths: Some(858),
            referrer_host: "news.example",
            screen_token: Some("token-a"),
            ..visit(NOW, "203.0.113.5")
        },
        // The same visitor again, and one more from the same address with
        // another browser.
        NewVisit {
            country: "IN",
            city: "Bhubaneswar",
            screen_token: Some("token-b"),
            ..visit(NOW + 1, "203.0.113.5")
        },
        NewVisit {
            country: "IN",
            city: "Cuttack",
            screen_token: Some("token-c"),
            ..phone
        },
        NewVisit {
            at: NOW + 2,
            ip: "2001:db8::7",
            country: "DE",
            city: "Springfield",
            ..phone
        },
        // A program: in the list of clicks, in no breakdown.
        NewVisit {
            user_agent: "curl/8.5.0",
            device: "other",
            os: "Other",
            browser: "Other",
            bot: true,
            country: "US",
            city: "Springfield",
            ..visit(NOW + 3, "198.51.100.1")
        },
        NewVisit {
            country: "US",
            city: "Springfield",
            ..visit(NOW + SECONDS, "198.51.100.2")
        },
        // Nothing known: no address, no device, no place.
        NewVisit {
            user_agent: "",
            device: "",
            os: "",
            browser: "",
            ..visit(NOW + 2 * SECONDS, "")
        },
        NewVisit {
            link_id: 8,
            country: "FR",
            city: "Paris",
            ..visit(NOW, "203.0.113.5")
        },
    ] {
        keep(db, kept).await;
    }
}

#[tokio::test]
async fn clicks_are_kept_and_counted_by_what_they_say() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        seed(db).await;
        let all = range(DAY, DAY + 2);

        // Newest first, bots included, with everything that was kept.
        let rows = db.visits(all, i64::MAX, 100).await.unwrap();
        assert_eq!(rows.len(), 7, "{which}");
        let first = rows.last().unwrap();
        assert_eq!(
            *first,
            Visit {
                id: first.id,
                clicked_at: NOW,
                device: "desktop".into(),
                os: "Linux".into(),
                browser: "Firefox".into(),
                referrer_host: "news.example".into(),
                bot: 0,
                screen_width: None,
                screen_height: None,
                country: "IN".into(),
                city: "Bhubaneswar".into(),
            },
            "{which}"
        );
        let times: Vec<i64> = rows.iter().map(|row| row.clicked_at - NOW).collect();
        assert_eq!(times, [2 * SECONDS, SECONDS, 3, 2, 0, 1, 0], "{which}");
        // The address and the user agent are stored as given.
        assert_eq!(
            db.texts_for_tests(
                "SELECT ip || ' ' || user_agent FROM link_visits WHERE link_id = 7 \
                 ORDER BY id LIMIT 1"
            )
            .await,
            [format!("203.0.113.5 {FIREFOX}")],
            "{which}"
        );
        assert_eq!(rows.iter().map(|row| row.bot).sum::<i64>(), 1, "{which}");
        // Pages: below an ID, at most so many; the range has both ends.
        let page = db.visits(all, rows[2].id, 2).await.unwrap();
        assert_eq!(page, rows[3..5], "{which}");
        assert_eq!(db.visits(all, rows[6].id, 9).await.unwrap(), []);
        let one_day = db.visits(range(DAY + 1, DAY + 1), i64::MAX, 9).await;
        assert_eq!(one_day.unwrap(), rows[1..2], "{which}");
        assert_eq!(
            db.visits(range(DAY - 9, DAY - 1), i64::MAX, 9).await,
            Ok(vec![])
        );
        assert_eq!(
            db.visits(range(DAY + 3, DAY + 9), i64::MAX, 9).await,
            Ok(vec![])
        );

        // Visitors: an address and a user agent together; the program and
        // the other link are left out.
        assert_eq!(db.visitors(all).await, Ok(5), "{which}");
        assert_eq!(db.visitors(range(DAY, DAY)).await, Ok(3), "{which}");
        assert_eq!(db.visitors(range(DAY + 1, DAY + 2)).await, Ok(2));
        assert_eq!(db.visitors(range(DAY + 3, DAY + 3)).await, Ok(0));

        // Breakdowns of people's clicks: most first, then by name; empty
        // values left out.
        let shares = |dimension| db.visit_shares(dimension, all, 10);
        assert_eq!(
            shares(Dimension::Device).await.unwrap(),
            [share("desktop", 3), share("phone", 2)],
            "{which}"
        );
        assert_eq!(
            shares(Dimension::Os).await.unwrap(),
            [share("Linux", 3), share("iOS", 2)],
            "{which}"
        );
        assert_eq!(
            shares(Dimension::Browser).await.unwrap(),
            [share("Firefox", 3), share("Safari", 2)],
            "{which}"
        );
        assert_eq!(
            shares(Dimension::Country).await.unwrap(),
            [share("IN", 3), share("DE", 1), share("US", 1)],
            "{which}"
        );
        for dimension in [
            Dimension::Device,
            Dimension::Os,
            Dimension::Browser,
            Dimension::Country,
        ] {
            let top = db.visit_shares(dimension, all, 1).await.unwrap();
            assert_eq!(top.len(), 1, "{which} {dimension:?}");
            assert_eq!(top[0].clicks, 3, "{which} {dimension:?}");
            let later = range(DAY + 1, DAY + 1);
            let later = db.visit_shares(dimension, later, 10).await.unwrap();
            assert_eq!(later.len(), 1, "{which} {dimension:?}");
            assert_eq!(later[0].clicks, 1, "{which} {dimension:?}");
            let none = range(DAY + 3, DAY + 9);
            assert_eq!(db.visit_shares(dimension, none, 10).await, Ok(vec![]));
        }
        // Cities of the same name in two countries are two cities.
        assert_eq!(
            db.visit_cities(all, 10).await.unwrap(),
            [
                CityClicks {
                    lat_tenths: Some(203),
                    lon_tenths: Some(858),
                    ..city("Bhubaneswar", "IN", 2)
                },
                city("Cuttack", "IN", 1),
                city("Springfield", "DE", 1),
                city("Springfield", "US", 1),
            ],
            "{which}"
        );
        assert_eq!(
            db.visit_cities(all, 1).await.unwrap()[0].lon_tenths,
            Some(858)
        );
        assert_eq!(
            db.visit_cities(range(DAY + 1, DAY + 1), 10).await.unwrap(),
            [city("Springfield", "US", 1)],
            "{which}"
        );
        assert_eq!(
            db.visit_cities(range(DAY - 1, DAY - 1), 10).await,
            Ok(vec![])
        );
    }
}

#[tokio::test]
async fn a_screen_size_is_written_once_by_its_token() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        seed(db).await;
        let all = range(DAY, DAY + 2);
        assert_eq!(db.visit_screens(all, 10).await, Ok(vec![]), "{which}");
        // No such token, or a click made before `since`.
        assert_eq!(db.set_visit_screen("nothing", 1, 1, 0).await, Ok(false));
        assert_eq!(
            db.set_visit_screen("token-a", 1, 1, NOW + 1).await,
            Ok(false)
        );
        assert_eq!(db.visit_screens(all, 10).await, Ok(vec![]), "{which}");
        // The token works once, for its own click, also at `since` itself.
        assert_eq!(
            db.set_visit_screen("token-a", 1920, 1080, NOW).await,
            Ok(true)
        );
        assert_eq!(db.set_visit_screen("token-a", 1, 1, NOW).await, Ok(false));
        assert_eq!(
            db.set_visit_screen("token-b", 1920, 1080, 0).await,
            Ok(true)
        );
        assert_eq!(db.set_visit_screen("token-c", 390, 844, 0).await, Ok(true));
        let rows = db.visits(all, i64::MAX, 100).await.unwrap();
        let sizes: Vec<_> = rows
            .iter()
            .map(|row| (row.screen_width, row.screen_height))
            .collect();
        let wide = (Some(1920), Some(1080));
        let none = (None, None);
        assert_eq!(
            sizes,
            [none, none, none, none, (Some(390), Some(844)), wide, wide],
            "{which}"
        );
        assert_eq!(
            db.visit_screens(all, 10).await.unwrap(),
            [screen(1920, 1080, 2), screen(390, 844, 1)],
            "{which}"
        );
        assert_eq!(
            db.visit_screens(all, 1).await.unwrap(),
            [screen(1920, 1080, 2)]
        );
        assert_eq!(
            db.visit_screens(range(DAY + 1, DAY + 2), 10).await,
            Ok(vec![])
        );
        assert_eq!(
            db.visit_screens(range(DAY - 2, DAY - 1), 10).await,
            Ok(vec![])
        );
        // A program's screen is in no breakdown, and a tie goes to the
        // narrower screen.
        keep(
            db,
            NewVisit {
                bot: true,
                screen_token: Some("token-bot"),
                ..visit(NOW, "198.51.100.1")
            },
        )
        .await;
        keep(
            db,
            NewVisit {
                screen_token: Some("token-d"),
                ..visit(NOW, "198.51.100.3")
            },
        )
        .await;
        assert_eq!(
            db.set_visit_screen("token-bot", 800, 600, 0).await,
            Ok(true)
        );
        assert_eq!(db.set_visit_screen("token-d", 360, 800, 0).await, Ok(true));
        assert_eq!(
            db.visit_screens(all, 10).await.unwrap(),
            [
                screen(1920, 1080, 2),
                screen(360, 800, 1),
                screen(390, 844, 1)
            ],
            "{which}"
        );
    }
}

#[tokio::test]
async fn old_clicks_are_deleted_for_good() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        seed(db).await;
        let all = range(DAY, DAY + 2);
        assert_eq!(db.delete_visits_before(NOW).await, Ok(0), "{which}");
        // Before a time, not at it: the click at NOW + 3 stays. The other
        // link's click at NOW goes too.
        assert_eq!(db.delete_visits_before(NOW + 3).await, Ok(5), "{which}");
        let left = db.visits(all, i64::MAX, 100).await.unwrap();
        let times: Vec<i64> = left.iter().map(|row| row.clicked_at - NOW).collect();
        assert_eq!(times, [2 * SECONDS, SECONDS, 3], "{which}");
        assert_eq!(db.delete_visits_before(i64::MAX).await, Ok(3), "{which}");
        assert_eq!(db.visits(all, i64::MAX, 100).await, Ok(vec![]), "{which}");
    }
}

#[tokio::test]
async fn visitors_are_counted_once_a_day_by_their_key() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        let keyed = |at, ip, visitor| NewVisit {
            visitor,
            ..visit(at, ip)
        };
        for kept in [
            // One key twice in a day: whatever else the rows say, it is
            // one visitor.
            keyed(NOW, "203.0.113.5", "k1"),
            keyed(NOW + 1, "203.0.113.6", "k1"),
            keyed(NOW + 2, "203.0.113.7", "k2"),
            // The next day the same person has another key, and the same
            // key would count again: once a day.
            keyed(NOW + SECONDS, "203.0.113.5", "k3"),
            keyed(NOW + SECONDS + 1, "203.0.113.5", "k1"),
            // A program is no visitor.
            NewVisit {
                bot: true,
                ..keyed(NOW, "198.51.100.1", "k9")
            },
            // Rows kept before keys: by address and user agent, per day.
            visit(NOW + 3, "192.0.2.1"),
            visit(NOW + 4, "192.0.2.1"),
            visit(NOW + 5, "192.0.2.2"),
        ] {
            keep(db, kept).await;
        }
        let both = range(DAY, DAY + 1);
        assert_eq!(db.visitors(range(DAY, DAY)).await, Ok(4), "{which}");
        assert_eq!(db.visitors(range(DAY + 1, DAY + 1)).await, Ok(2));
        assert_eq!(db.visitors(both).await, Ok(6), "{which}");
        // Blanking the addresses and user agents changes no keyed count;
        // the rows without a key of one day become one visitor.
        assert_eq!(
            db.blank_visit_identifiers_before(i64::MAX).await,
            Ok(9),
            "{which}"
        );
        assert_eq!(db.visitors(range(DAY, DAY)).await, Ok(3), "{which}");
        assert_eq!(db.visitors(both).await, Ok(5), "{which}");
    }
}

#[tokio::test]
async fn old_addresses_and_user_agents_are_blanked_and_the_rows_kept() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        seed(db).await;
        let all = range(DAY, DAY + 2);
        let before = db.visits(all, i64::MAX, 100).await.unwrap();
        let identifiers = || {
            db.texts_for_tests(
                "SELECT ip || ' ' || user_agent FROM link_visits ORDER BY clicked_at, id",
            )
        };
        assert_eq!(db.blank_visit_identifiers_before(NOW).await, Ok(0));
        // Before a time, not at it, on every link: the program's click at
        // NOW + 3 keeps them.
        assert_eq!(
            db.blank_visit_identifiers_before(NOW + 3).await,
            Ok(5),
            "{which}"
        );
        let blank = " ".to_string();
        assert_eq!(
            identifiers().await,
            [
                blank.clone(),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                blank.clone(),
                "198.51.100.1 curl/8.5.0".to_string(),
                format!("198.51.100.2 {FIREFOX}"),
                blank.clone(),
            ],
            "{which}"
        );
        // Rows already blank are not written again.
        assert_eq!(db.blank_visit_identifiers_before(NOW + 3).await, Ok(0));
        assert_eq!(
            db.blank_visit_identifiers_before(i64::MAX).await,
            Ok(2),
            "{which}"
        );
        // Everything else of every row stays.
        assert_eq!(db.visits(all, i64::MAX, 100).await, Ok(before), "{which}");
        // A row with an address and no user agent is blanked too.
        keep(
            db,
            NewVisit {
                user_agent: "",
                ..visit(NOW, "192.0.2.1")
            },
        )
        .await;
        assert_eq!(db.blank_visit_identifiers_before(i64::MAX).await, Ok(1));
    }
}

#[tokio::test]
async fn a_day_has_one_secret_until_it_is_deleted() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        assert_eq!(
            db.visitor_salt(DAY, "first", NOW).await.as_deref(),
            Ok("first"),
            "{which}"
        );
        // The day keeps the secret it has.
        assert_eq!(
            db.visitor_salt(DAY, "second", NOW).await.as_deref(),
            Ok("first")
        );
        assert_eq!(
            db.visitor_salt(DAY + 1, "second", NOW).await.as_deref(),
            Ok("second")
        );
        // Two servers asking at once get one secret.
        let (a, b) = tokio::join!(
            db.visitor_salt(DAY + 2, "a", NOW),
            db.visitor_salt(DAY + 2, "b", NOW)
        );
        assert_eq!(a, b, "{which}");
        // The days before a day go; that day and later stay.
        assert_eq!(db.delete_visitor_salts_before(DAY).await, Ok(0));
        assert_eq!(db.delete_visitor_salts_before(DAY + 1).await, Ok(1));
        assert_eq!(
            db.visitor_salt(DAY + 1, "third", NOW).await.as_deref(),
            Ok("second")
        );
        // A deleted day's secret is never made again from the old one.
        assert_eq!(
            db.visitor_salt(DAY, "fourth", NOW).await.as_deref(),
            Ok("fourth"),
            "{which}"
        );
        assert_eq!(db.delete_visitor_salts_before(DAY + 9).await, Ok(3));
    }
}

#[tokio::test]
async fn one_visitor_is_erased_by_address() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        seed(db).await;
        // The same visitor as a dual-stack socket writes the address.
        keep(db, visit(NOW + 4, "::ffff:203.0.113.5")).await;
        let addresses = || db.texts_for_tests("SELECT ip FROM link_visits ORDER BY id");
        assert_eq!(addresses().await.len(), 9, "{which}");
        // Nobody has this one.
        assert_eq!(
            db.delete_visits_from("192.0.2.9", "::ffff:192.0.2.9").await,
            Ok(0)
        );
        assert_eq!(addresses().await.len(), 9, "{which}");
        // Both forms go, on every link; other visitors stay.
        assert_eq!(
            db.delete_visits_from("203.0.113.5", "::ffff:203.0.113.5")
                .await,
            Ok(4),
            "{which}"
        );
        assert_eq!(
            addresses().await,
            [
                "203.0.113.9",
                "2001:db8::7",
                "198.51.100.1",
                "198.51.100.2",
                ""
            ],
            "{which}"
        );
        // An address with one form is given twice.
        assert_eq!(
            db.delete_visits_from("2001:db8::7", "2001:db8::7").await,
            Ok(1),
            "{which}"
        );
        assert_eq!(addresses().await.len(), 4, "{which}");
    }
}

#[tokio::test]
async fn a_link_keeps_only_so_many_clicks_a_day() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        // One short of the cap, written in one statement.
        db.execute_raw_for_tests(
            "INSERT INTO link_visits (link_id, clicked_at, day) \
             WITH RECURSIVE numbers (n) AS \
             (SELECT 1 UNION ALL SELECT n + 1 FROM numbers WHERE n < 9999) \
             SELECT 7, 1700000000, 19675 FROM numbers",
        )
        .await;
        assert_eq!(MAX_VISITS_PER_DAY, 10_000);
        let last = visit(NOW, "203.0.113.5");
        assert_eq!(db.record_visit(&last).await, Ok(true), "{which}");
        assert_eq!(db.record_visit(&last).await, Ok(false), "{which}");
        // Other days and other links have their own cap.
        let tomorrow = visit(NOW + SECONDS, "203.0.113.5");
        assert_eq!(db.record_visit(&tomorrow).await, Ok(true), "{which}");
        let other = NewVisit { link_id: 8, ..last };
        assert_eq!(db.record_visit(&other).await, Ok(true), "{which}");
        let kept = db.visits(range(DAY, DAY), i64::MAX, 20_000).await.unwrap();
        assert_eq!(kept.len(), 10_000, "{which}");
        // The day is the click's UTC day, also before 1970.
        let early = visit(-1, "203.0.113.5");
        assert_eq!(db.record_visit(&early).await, Ok(true), "{which}");
        assert_eq!(
            db.visits(range(-1, -1), i64::MAX, 9).await.unwrap().len(),
            1
        );
    }
}

#[tokio::test]
async fn every_method_reports_failure() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    db.close().await;
    let failed = |result: Result<(), DbError>| {
        assert!(matches!(result, Err(DbError::Failed(_))), "{result:?}");
    };
    let all = range(DAY, DAY);
    failed(db.record_visit(&visit(NOW, "")).await.map(drop));
    failed(db.set_visit_screen("a", 1, 1, 0).await.map(drop));
    failed(db.delete_visits_before(NOW).await.map(drop));
    failed(db.blank_visit_identifiers_before(NOW).await.map(drop));
    failed(db.visitor_salt(DAY, "a", NOW).await.map(drop));
    failed(db.delete_visitor_salts_before(DAY).await.map(drop));
    failed(db.delete_visits_from("a", "b").await.map(drop));
    failed(db.visitors(all).await.map(drop));
    failed(db.visit_shares(Dimension::Device, all, 1).await.map(drop));
    failed(db.visit_cities(all, 1).await.map(drop));
    failed(db.visit_screens(all, 1).await.map(drop));
    failed(db.visits(all, i64::MAX, 1).await.map(drop));
}
