// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit;
use crate::{Change, Click, NewLink, NewUser, NewVisit, Role};

/// 2023-11-14 22:13:20 UTC.
const NOW: i64 = 1_700_000_000;
const DAY: i64 = 19_675;
const SECONDS: i64 = 86_400;

fn day(day: i64, clicks: i64, bots: i64) -> DayClicks {
    DayClicks { day, clicks, bots }
}

fn top(id: i64, slug: &str, title: &str, clicks: i64) -> TopLink {
    TopLink {
        id,
        slug: slug.into(),
        title: title.into(),
        clicks,
    }
}

/// A user, their personal workspace and a second user's, with links
/// `one`, `two` and `three` in the first and `other` in the second.
async fn world(db: &Db) -> (i64, i64, [i64; 4]) {
    let mut workspaces = Vec::new();
    for email in ["ada@example.com", "bob@example.com"] {
        let user = db
            .create_user(&NewUser {
                email,
                name: "Someone",
                role: Role::Member,
                password_hash: "hash",
                change: Change { at: NOW, by: None },
                email_verified: true,
            })
            .await
            .unwrap();
        workspaces.push((user.id, db.workspaces(user.id).await.unwrap()[0].id));
    }
    let mut ids = Vec::new();
    for (slug, title, (user, workspace)) in [
        ("one", "The first", workspaces[0]),
        ("two", "", workspaces[0]),
        ("three", "", workspaces[0]),
        ("other", "", workspaces[1]),
    ] {
        let new = NewLink {
            workspace_id: workspace,
            slug,
            target_url: "https://example.com",
            title,
            expires_at: None,
            disabled_at: None,
            mobile_only: false,
            tags: &[],
            change: Change {
                at: NOW,
                by: Some(user),
            },
        };
        ids.push(db.create_link(&new).await.unwrap().id);
    }
    (
        workspaces[0].1,
        workspaces[1].1,
        [ids[0], ids[1], ids[2], ids[3]],
    )
}

async fn click(db: &Db, link_id: i64, at: i64, bot: bool) {
    db.record_click(&Click {
        link_id,
        at,
        referrer_host: "",
        bot,
    })
    .await
    .unwrap();
}

async fn visit(db: &Db, link_id: i64, at: i64, ip: &str, bot: bool) {
    placed(db, link_id, at, ip, bot, "").await;
}

async fn placed(db: &Db, link_id: i64, at: i64, ip: &str, bot: bool, country: &str) {
    keyed(db, link_id, at, ip, bot, country, "").await;
}

async fn keyed(db: &Db, link_id: i64, at: i64, ip: &str, bot: bool, country: &str, visitor: &str) {
    let kept = db
        .record_visit(&NewVisit {
            link_id,
            at,
            ip,
            user_agent: "Firefox",
            device: "desktop",
            os: "Linux",
            browser: "Firefox",
            referrer_host: "",
            bot,
            country,
            city: "",
            lat_tenths: None,
            lon_tenths: None,
            screen_token: None,
            visitor,
        })
        .await
        .unwrap();
    assert!(kept);
}

#[tokio::test]
async fn a_workspace_sums_its_links() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        let (mine, theirs, [one, two, three, other]) = world(db).await;
        assert_eq!(db.count_links(mine).await.unwrap(), 3, "{which}");
        assert_eq!(db.count_links(theirs).await.unwrap(), 1, "{which}");
        assert_eq!(db.count_links(-1).await.unwrap(), 0, "{which}");
        for (link, at, bot) in [
            (one, NOW, false),
            (one, NOW + 1, false),
            (one, NOW + 2, true),
            (two, NOW, false),
            (two, NOW + SECONDS, false),
            (three, NOW - 3 * SECONDS, false),
            // Another workspace's clicks are not this one's.
            (other, NOW, false),
        ] {
            click(db, link, at, bot).await;
        }
        assert_eq!(
            db.workspace_clicks_per_day(mine, DAY - 3, DAY + 1)
                .await
                .unwrap(),
            [day(DAY - 3, 1, 0), day(DAY, 4, 1), day(DAY + 1, 1, 0)],
            "{which}"
        );
        // Both ends are included; a day without clicks is absent.
        assert_eq!(
            db.workspace_clicks_per_day(mine, DAY, DAY).await.unwrap(),
            [day(DAY, 4, 1)],
            "{which}"
        );
        assert_eq!(
            db.workspace_clicks_per_day(mine, DAY - 2, DAY - 1)
                .await
                .unwrap(),
            []
        );
        // Most clicks first; a link without clicks in the range is absent.
        assert_eq!(
            db.workspace_top_links(mine, DAY, DAY + 1, 10)
                .await
                .unwrap(),
            [top(one, "one", "The first", 3), top(two, "two", "", 2)],
            "{which}"
        );
        assert_eq!(
            db.workspace_top_links(mine, DAY, DAY + 1, 1).await.unwrap(),
            [top(one, "one", "The first", 3)],
            "{which}"
        );
        // On a tie, the newest link first.
        assert_eq!(
            db.workspace_top_links(mine, DAY - 3, DAY - 3, 10)
                .await
                .unwrap(),
            [top(three, "three", "", 1)],
            "{which}"
        );
        click(db, one, NOW - 3 * SECONDS, false).await;
        assert_eq!(
            db.workspace_top_links(mine, DAY - 3, DAY - 3, 10)
                .await
                .unwrap(),
            [top(three, "three", "", 1), top(one, "one", "The first", 1)],
            "{which}"
        );
        // A deleted link's clicks still count for the workspace, but it is
        // no longer among its links.
        let change = Change { at: NOW, by: None };
        assert!(db.delete_link(one, &change).await.unwrap());
        assert_eq!(db.count_links(mine).await.unwrap(), 2, "{which}");
        assert_eq!(
            db.workspace_clicks_per_day(mine, DAY, DAY).await.unwrap(),
            [day(DAY, 4, 1)],
            "{which}"
        );
        assert_eq!(
            db.workspace_top_links(mine, DAY, DAY + 1, 10)
                .await
                .unwrap(),
            [top(two, "two", "", 2)],
            "{which}"
        );
    }
}

#[tokio::test]
async fn visitors_are_counted_across_links() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        let (mine, theirs, [one, two, _, other]) = world(db).await;
        for (link, at, ip, bot) in [
            // The same visitor on two links is one visitor.
            (one, NOW, "203.0.113.1", false),
            (two, NOW + 1, "203.0.113.1", false),
            (two, NOW + 2, "203.0.113.2", false),
            // Programs are not visitors.
            (one, NOW + 3, "203.0.113.3", true),
            // Outside the range.
            (one, NOW + SECONDS, "203.0.113.4", false),
            // Another workspace.
            (other, NOW, "203.0.113.5", false),
        ] {
            visit(db, link, at, ip, bot).await;
        }
        assert_eq!(
            db.workspace_visitors(mine, DAY, DAY).await.unwrap(),
            2,
            "{which}"
        );
        assert_eq!(
            db.workspace_visitors(mine, DAY, DAY + 1).await.unwrap(),
            3,
            "{which}"
        );
        assert_eq!(
            db.workspace_visitors(theirs, DAY, DAY).await.unwrap(),
            1,
            "{which}"
        );
        assert_eq!(
            db.workspace_visitors(mine, DAY + 2, DAY + 9).await.unwrap(),
            0,
            "{which}"
        );
        // By their key of the day: one key on two links is one visitor,
        // and counts again on another day.
        for (link, at) in [
            (one, NOW + 2 * SECONDS),
            (two, NOW + 2 * SECONDS + 1),
            (one, NOW + 3 * SECONDS),
        ] {
            keyed(db, link, at, "203.0.113.6", false, "", "key").await;
        }
        assert_eq!(
            db.workspace_visitors(mine, DAY + 2, DAY + 2).await.unwrap(),
            1,
            "{which}"
        );
        assert_eq!(
            db.workspace_visitors(mine, DAY + 2, DAY + 9).await.unwrap(),
            2,
            "{which}"
        );
    }
}

fn share(name: &str, clicks: i64) -> Share {
    Share {
        name: name.into(),
        clicks,
    }
}

#[tokio::test]
async fn countries_are_counted_across_links() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        let (mine, _, [one, two, _, other]) = world(db).await;
        for (link, at, bot, country) in [
            (one, NOW, false, "IN"),
            (two, NOW, false, "IN"),
            (two, NOW, false, "DE"),
            (one, NOW, false, "AT"),
            // Programs, no country, another day, another workspace.
            (one, NOW, true, "US"),
            (one, NOW, false, ""),
            (one, NOW + SECONDS, false, "FR"),
            (other, NOW, false, "BR"),
        ] {
            placed(db, link, at, "203.0.113.1", bot, country).await;
        }
        // Most clicks first, then by code.
        assert_eq!(
            db.workspace_countries(mine, DAY, DAY).await.unwrap(),
            [share("IN", 2), share("AT", 1), share("DE", 1)],
            "{which}"
        );
        assert_eq!(
            db.workspace_countries(mine, DAY + 1, DAY + 1)
                .await
                .unwrap(),
            [share("FR", 1)],
            "{which}"
        );
        assert_eq!(
            db.workspace_countries(mine, DAY + 2, DAY + 3)
                .await
                .unwrap(),
            []
        );
    }
}

#[tokio::test]
async fn faults_are_reported() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    db.close().await;
    let failed = |result: Result<(), DbError>| {
        assert!(matches!(result, Err(DbError::Failed(_))), "{result:?}");
    };
    failed(db.count_links(1).await.map(drop));
    failed(db.workspace_clicks_per_day(1, DAY, DAY).await.map(drop));
    failed(db.workspace_top_links(1, DAY, DAY, 1).await.map(drop));
    failed(db.workspace_visitors(1, DAY, DAY).await.map(drop));
    failed(db.workspace_countries(1, DAY, DAY).await.map(drop));
}
