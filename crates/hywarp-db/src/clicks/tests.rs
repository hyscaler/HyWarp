// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit;
use crate::{Change, NewLink, NewUser, Role, WorkspaceRole};

/// 2023-11-14 22:13:20 UTC.
const NOW: i64 = 1_700_000_000;
const DAY: i64 = 19_675;
const SECONDS: i64 = 86_400;

fn click<'a>(link_id: i64, at: i64, host: &'a str, bot: bool) -> Click<'a> {
    Click {
        link_id,
        at,
        referrer_host: host,
        bot,
    }
}

fn day(day: i64, clicks: i64, bots: i64) -> DayClicks {
    DayClicks { day, clicks, bots }
}

fn host(host: &str, clicks: i64) -> HostClicks {
    HostClicks {
        host: host.into(),
        clicks,
    }
}

#[test]
fn days_start_at_midnight_utc() {
    let day_of = |at| click(1, at, "", false).day();
    assert_eq!(day_of(0), 0);
    assert_eq!(day_of(SECONDS - 1), 0);
    assert_eq!(day_of(SECONDS), 1);
    assert_eq!(day_of(NOW), DAY);
    assert_eq!(day_of(-1), -1);
}

#[tokio::test]
async fn clicks_are_counted_per_day_host_and_bot() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        for (link, at, referrer, bot) in [
            (7, NOW, "", false),
            (7, NOW + 5, "news.example", false),
            (7, NOW + 6, "news.example", false),
            (7, NOW + 7, "news.example", true),
            (7, NOW + 8, "blog.example", false),
            (7, NOW + SECONDS, "blog.example", false),
            (7, NOW + 2 * SECONDS, "", true),
            // Another link's clicks are not this one's.
            (8, NOW, "news.example", false),
        ] {
            db.record_click(&click(link, at, referrer, bot))
                .await
                .unwrap();
        }
        assert_eq!(
            db.clicks_per_day(7, DAY, DAY + 2).await.unwrap(),
            [day(DAY, 5, 1), day(DAY + 1, 1, 0), day(DAY + 2, 1, 1)],
            "{which}"
        );
        // The range includes both ends, and a day without clicks is absent.
        assert_eq!(
            db.clicks_per_day(7, DAY + 1, DAY + 1).await.unwrap(),
            [day(DAY + 1, 1, 0)],
            "{which}"
        );
        assert_eq!(db.clicks_per_day(7, DAY - 5, DAY - 1).await.unwrap(), []);
        assert_eq!(db.clicks_per_day(7, DAY + 3, DAY + 9).await.unwrap(), []);
        assert_eq!(db.clicks_per_day(9, DAY, DAY + 2).await.unwrap(), []);
        // Hosts: most clicks first, then by name; none without a host.
        assert_eq!(
            db.top_referrers(7, DAY, DAY + 2, 10).await.unwrap(),
            [host("news.example", 3), host("blog.example", 2)],
            "{which}"
        );
        assert_eq!(
            db.top_referrers(7, DAY, DAY, 10).await.unwrap(),
            [host("news.example", 3), host("blog.example", 1)],
            "{which}"
        );
        assert_eq!(
            db.top_referrers(7, DAY, DAY + 2, 1).await.unwrap(),
            [host("news.example", 3)]
        );
        assert_eq!(
            db.top_referrers(7, DAY + 1, DAY + 1, 10).await.unwrap(),
            [host("blog.example", 1)]
        );
        assert_eq!(db.top_referrers(7, DAY + 2, DAY + 2, 10).await.unwrap(), []);
        assert_eq!(db.top_referrers(9, DAY, DAY + 2, 10).await.unwrap(), []);
        // A tie goes to the host that sorts first.
        db.record_click(&click(8, NOW, "a.example", false))
            .await
            .unwrap();
        assert_eq!(
            db.top_referrers(8, DAY, DAY, 10).await.unwrap(),
            [host("a.example", 1), host("news.example", 1)],
            "{which}"
        );
    }
}

#[tokio::test]
async fn a_row_made_in_between_is_counted_into() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        let first = click(3, NOW, "race.example", false);
        // The update finds no row; another click inserts it before this
        // one does; the insert is refused and the update retried.
        db.bump(
            &first,
            Box::pin(async {
                db.insert_click(&first, "race.example").await.unwrap();
            }),
        )
        .await
        .unwrap();
        assert_eq!(
            db.clicks_per_day(3, DAY, DAY).await.unwrap(),
            [day(DAY, 2, 0)],
            "{which}"
        );
        assert_eq!(
            db.insert_click(&first, "race.example").await,
            Err(DbError::Conflict),
            "{which}"
        );
    }
}

#[tokio::test]
async fn hosts_beyond_the_cap_are_counted_without_a_host() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        let name = |n: i64| format!("h{n}.example");
        // One short of the cap: the next host is still kept.
        for n in 1..MAX_HOSTS_PER_DAY {
            db.record_click(&click(5, NOW, &name(n), false))
                .await
                .unwrap();
        }
        db.record_click(&click(5, NOW, "last.example", false))
            .await
            .unwrap();
        assert_eq!(
            db.hosts_of_the_day(&click(5, NOW, "", false))
                .await
                .unwrap(),
            MAX_HOSTS_PER_DAY,
            "{which}"
        );
        // At the cap, others count under no host: first an insert, then
        // an update of that row, for a human and for a bot.
        for (host, bot) in [
            ("x.example", false),
            ("y.example", false),
            ("z.example", true),
        ] {
            db.record_click(&click(5, NOW + 1, host, bot))
                .await
                .unwrap();
        }
        let hosts = db.top_referrers(5, DAY, DAY, 100).await.unwrap();
        assert_eq!(hosts.len() as i64, MAX_HOSTS_PER_DAY, "{which}");
        assert!(hosts.iter().all(|h| h.clicks == 1 && h.host != "x.example"));
        assert_eq!(
            db.clicks_per_day(5, DAY, DAY).await.unwrap(),
            [day(DAY, MAX_HOSTS_PER_DAY + 3, 1)],
            "{which}"
        );
        // A host already kept goes on counting under its own name, and
        // other days and links have their own cap.
        db.record_click(&click(5, NOW + 2, "last.example", false))
            .await
            .unwrap();
        db.record_click(&click(5, NOW + SECONDS, "x.example", false))
            .await
            .unwrap();
        db.record_click(&click(6, NOW, "x.example", false))
            .await
            .unwrap();
        assert_eq!(
            db.top_referrers(5, DAY, DAY + 1, 1).await.unwrap(),
            [host("last.example", 2)],
            "{which}"
        );
        assert_eq!(
            db.top_referrers(6, DAY, DAY, 5).await.unwrap(),
            [host("x.example", 1)]
        );
        assert!(
            db.top_referrers(5, DAY + 1, DAY + 1, 5)
                .await
                .unwrap()
                .contains(&host("x.example", 1))
        );
    }
}

#[tokio::test]
async fn links_carry_their_clicks_and_keep_them_when_deleted() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = format!("{:?}", db.backend().kind());
        let ada = db
            .create_user(&NewUser {
                email: "ada@example.com",
                name: "Ada",
                role: Role::Member,
                password_hash: "hash",
                change: Change { at: NOW, by: None },
                email_verified: true,
            })
            .await
            .unwrap();
        let workspace = db.workspaces(ada.id).await.unwrap().remove(0);
        assert_eq!(workspace.role, WorkspaceRole::Owner);
        let change = Change {
            at: NOW,
            by: Some(ada.id),
        };
        let mut links = Vec::new();
        for slug in ["one", "two"] {
            let new = NewLink {
                workspace_id: workspace.id,
                slug,
                target_url: "https://example.com",
                title: "",
                expires_at: None,
                disabled_at: None,
                mobile_only: false,
                tags: &[],
                change,
            };
            links.push(db.create_link(&new).await.unwrap());
        }
        let (one, two) = (links[0].id, links[1].id);
        assert_eq!((links[0].clicks, links[1].clicks), (0, 0), "{which}");
        for (link, referrer) in [(one, ""), (one, "a.example"), (one, "a.example"), (two, "")] {
            db.record_click(&click(link, NOW, referrer, false))
                .await
                .unwrap();
        }
        assert_eq!(db.link(one).await.unwrap().unwrap().clicks, 3, "{which}");
        let (page, _) = db
            .list_links(workspace.id, None, None, 10, 0)
            .await
            .unwrap();
        let counts: Vec<(&str, i64)> = page.iter().map(|l| (l.slug.as_str(), l.clicks)).collect();
        assert_eq!(counts, [("two", 1), ("one", 3)], "{which}");
        // Deleting a link keeps its counts, and so does restoring it.
        assert!(db.delete_link(one, &change).await.unwrap());
        let (deleted, _) = db.list_deleted_links(workspace.id, 10, 0).await.unwrap();
        assert_eq!(deleted[0].clicks, 3, "{which}");
        assert_eq!(db.clicks_per_day(one, DAY, DAY).await.unwrap().len(), 1);
        let restored = db.restore_link(one, &change).await.unwrap().unwrap();
        assert_eq!(restored.clicks, 3, "{which}");
    }
}

#[tokio::test]
async fn faults_are_reported() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    let failed = |result: Result<(), DbError>| {
        assert!(matches!(result, Err(DbError::Failed(_))), "{result:?}");
    };
    // The pool closes after the update found nothing: a host to count
    // fails at the cap check, no host at the insert.
    for host in ["a.example", ""] {
        let t = testkit::sqlite().await;
        let db = &t.db;
        failed(
            db.bump(&click(1, NOW, host, false), Box::pin(db.close()))
                .await,
        );
    }
    // A host over the cap whose update of the no-host row fails.
    {
        let t = testkit::sqlite().await;
        let db = &t.db;
        for n in 0..=MAX_HOSTS_PER_DAY {
            db.record_click(&click(1, NOW, &format!("h{n}.example"), false))
                .await
                .unwrap();
        }
        let fault = async {
            db.execute_raw_for_tests(
                "CREATE TRIGGER f BEFORE UPDATE ON link_clicks \
                 BEGIN SELECT RAISE(ABORT, 'fault'); END",
            )
            .await;
        };
        failed(
            db.bump(&click(1, NOW, "over.example", false), Box::pin(fault))
                .await,
        );
    }
    db.close().await;
    failed(db.record_click(&click(1, NOW, "", false)).await);
    failed(db.clicks_per_day(1, DAY, DAY).await.map(drop));
    failed(db.top_referrers(1, DAY, DAY, 1).await.map(drop));
}
