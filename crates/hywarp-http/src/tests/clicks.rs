// SPDX-License-Identifier: AGPL-3.0-or-later

//! Click statistics: counting at the redirect and reading them back
//! (docs/adr/0013-click-statistics.md).

use std::time::Duration;

use super::links::{link, organization, personal};
use super::*;
use crate::click_queue::Job;

const TOKEN: &str = "a metrics token of thirty-two chars";
const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:120.0) Gecko/20100101 Firefox/120.0";

/// Clicks are counted after the redirect is answered: waits until the link
/// has `expected`.
async fn counted(world: &World, id: i64, expected: i64) {
    for _ in 0..500 {
        let link = world.t.db.link(id).await.unwrap().unwrap();
        if link.clicks == expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    unreachable!("link {id} never reached {expected} clicks");
}

/// Gives clicks that should not be counted time to be, wrongly.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(100)).await;
}

async fn stats(client: &mut Client, id: i64, query: &str) -> Answer {
    client
        .call(
            Method::GET,
            &format!("/api/v1/links/{id}/stats{query}"),
            None,
        )
        .await
}

#[tokio::test]
async fn redirects_count_clicks() {
    let world = World::with_env(&[("METRICS_TOKEN", TOKEN)]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let id = link(&mut ada, mine, "Launch").await;
    let mut visitor = world.client();
    let visit = |headers: &'static [(&'static str, &'static str)]| {
        let mut visitor = world.client();
        async move {
            let answer = visitor
                .call_with(Method::GET, "/Launch", None, headers)
                .await;
            assert_eq!(answer.status, StatusCode::FOUND);
        }
    };

    // Not counted: HEAD, an unknown slug, a reserved name.
    visitor.call(Method::HEAD, "/Launch", None).await;
    visitor.call(Method::GET, "/nothing", None).await;
    visitor.call(Method::GET, "/dashboard", None).await;
    // A person from a page, with the path and query that must not be kept.
    visit(&[
        ("user-agent", FIREFOX),
        (
            "referer",
            "https://News.Example.com/a/story?token=secret#top",
        ),
    ])
    .await;
    // A command line client with no referrer.
    visit(&[("user-agent", "curl/8.5.0")]).await;
    // No user agent, and a referrer from the dashboard itself.
    visit(&[("referer", "http://127.0.0.1:8080/links")]).await;
    // A referrer that is not a web page or not a host name.
    visit(&[
        ("user-agent", FIREFOX),
        ("referer", "android-app://com.example"),
    ])
    .await;
    visit(&[("user-agent", FIREFOX), ("referer", "https://10.0.0.7/x")]).await;
    counted(&world, id, 5).await;
    settle().await;
    assert_eq!(world.t.db.link(id).await.unwrap().unwrap().clicks, 5);

    let answer = stats(&mut ada, id, "").await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    let json = answer.json();
    assert_eq!(json["link_id"], id);
    assert_eq!(json["total"], 5);
    assert_eq!(json["range_clicks"], 5);
    // curl, and the request with no user agent.
    assert_eq!(json["range_bots"], 2);
    assert_eq!(json["from"], "2023-10-16");
    assert_eq!(json["to"], "2023-11-14");
    let series = json["series"].as_array().unwrap();
    assert_eq!(series.len(), 30);
    assert_eq!(
        series[0],
        json!({"day": "2023-10-16", "clicks": 0, "bots": 0})
    );
    assert_eq!(
        series[29],
        json!({"day": "2023-11-14", "clicks": 5, "bots": 2})
    );
    // The host alone: no path, query, port or scheme.
    assert_eq!(
        json["referrers"],
        json!([{"host": "news.example.com", "clicks": 1}])
    );
    assert!(!json.to_string().contains("secret"));

    // The list carries the totals.
    let list = ada
        .call(
            Method::GET,
            &format!("/api/v1/workspaces/{mine}/links"),
            None,
        )
        .await;
    assert_eq!(list.json()["items"][0]["clicks"], 5);
    let one = ada
        .call(Method::GET, &format!("/api/v1/links/{id}"), None)
        .await;
    assert_eq!(one.json()["clicks"], 5);

    // The next UTC day starts a new count.
    world.clock.advance(86_400);
    visit(&[
        ("user-agent", FIREFOX),
        ("referer", "https://news.example.com/"),
    ])
    .await;
    counted(&world, id, 6).await;
    let json = stats(&mut ada, id, "?days=2").await.json();
    assert_eq!(json["total"], 6);
    assert_eq!(json["range_clicks"], 6);
    assert_eq!(
        json["series"],
        json!([
            {"day": "2023-11-14", "clicks": 5, "bots": 2},
            {"day": "2023-11-15", "clicks": 1, "bots": 0},
        ])
    );
    assert_eq!(
        json["referrers"],
        json!([{"host": "news.example.com", "clicks": 2}])
    );
    let json = stats(&mut ada, id, "?days=1").await.json();
    assert_eq!(
        json["series"],
        json!([{"day": "2023-11-15", "clicks": 1, "bots": 0}])
    );
    assert_eq!(
        (json["range_clicks"].clone(), json["total"].clone()),
        (json!(1), json!(6))
    );

    // The range is bounded: at least a day, at most 366.
    for (query, days) in [
        ("?days=0", 1),
        ("?days=-4", 1),
        ("?days=100000", 366),
        ("?days=366", 366),
        ("?days=365", 365),
        ("", 30),
    ] {
        let json = stats(&mut ada, id, query).await.json();
        assert_eq!(json["series"].as_array().unwrap().len(), days, "{query}");
    }
    let json = stats(&mut ada, id, "?days=366").await.json();
    assert_eq!(json["from"], "2022-11-15");
    assert_eq!(
        stats(&mut ada, id, "?days=x").await.status,
        StatusCode::BAD_REQUEST
    );

    // Redirects, but not clicks, are in the metrics: the HEAD counted.
    let bearer = format!("Bearer {TOKEN}");
    let text = String::from_utf8(
        visitor
            .call_with(Method::GET, "/metrics", None, &[("authorization", &bearer)])
            .await
            .bytes,
    )
    .unwrap();
    assert!(text.contains("hywarp_redirects_total 7\n"), "{text}");
    assert!(text.contains("hywarp_clicks_lost_total 0\n"), "{text}");
}

#[tokio::test]
async fn statistics_follow_the_workspace_roles() {
    let world = World::new().await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut bob, bob_user) = world.signed_in("bob@example.com", Role::Member).await;
    let (mut eve, _) = world.signed_in("eve@example.com", Role::Admin).await;
    let org = organization(&world, &[(&ada_user, "owner"), (&bob_user, "viewer")]).await;
    let id = link(&mut ada, org, "team").await;
    world.client().call(Method::GET, "/team", None).await;
    counted(&world, id, 1).await;

    // Every member reads them, a viewer too.
    for client in [&mut ada, &mut bob] {
        let answer = stats(client, id, "").await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.json()["total"], 1);
    }
    // Others get a 404, as if there were no such link, a site admin too;
    // so does a link that does not exist, and a visitor not signed in gets 401.
    problem(&stats(&mut eve, id, "").await, StatusCode::NOT_FOUND);
    problem(&stats(&mut ada, id + 100, "").await, StatusCode::NOT_FOUND);
    problem(
        &stats(&mut world.client(), id, "").await,
        StatusCode::UNAUTHORIZED,
    );

    // A deleted link keeps its statistics, and no longer counts.
    let path = format!("/api/v1/links/{id}");
    assert_eq!(
        ada.call(Method::DELETE, &path, None).await.status,
        StatusCode::NO_CONTENT
    );
    let gone = world.client().call(Method::GET, "/team", None).await;
    assert_ne!(gone.status, StatusCode::FOUND);
    settle().await;
    let answer = stats(&mut bob, id, "").await;
    assert_eq!(answer.json()["total"], 1);
    assert_eq!(answer.json()["range_clicks"], 1);
    problem(&stats(&mut eve, id, "").await, StatusCode::NOT_FOUND);
    let deleted = ada
        .call(
            Method::GET,
            &format!("/api/v1/workspaces/{org}/links/deleted"),
            None,
        )
        .await;
    assert_eq!(deleted.json()["items"][0]["clicks"], 1);

    // Restored, it goes on from where it was.
    let restored = ada
        .call(Method::POST, &format!("{path}/restore"), None)
        .await;
    assert_eq!(restored.json()["clicks"], 1);
    world.client().call(Method::GET, "/team", None).await;
    counted(&world, id, 2).await;

    // A deleted workspace is out of reach.
    world
        .t
        .db
        .execute_raw_for_tests(
            "UPDATE workspaces SET deleted_at = 1, deleted_id = id WHERE slug = 'acme'",
        )
        .await;
    problem(&stats(&mut ada, id, "").await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_click_that_cannot_be_recorded_does_not_fail_the_redirect() {
    let world = World::with_env(&[("METRICS_TOKEN", TOKEN)]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    link(&mut ada, mine, "Launch").await;
    // Counting fails: the table cannot be written, though the link can
    // still be read through a view of it.
    world
        .t
        .db
        .execute_raw_for_tests("DROP TABLE link_clicks")
        .await;
    world
        .t
        .db
        .execute_raw_for_tests(
            "CREATE VIEW link_clicks AS SELECT 0 AS link_id, 0 AS clicks WHERE 0",
        )
        .await;
    let answer = world.client().call(Method::GET, "/Launch", None).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    assert_eq!(answer.header(header::LOCATION), "https://example.com/x");
    let bearer = format!("Bearer {TOKEN}");
    let mut scraper = world.client();
    for _ in 0..500 {
        let text = scraper
            .call_with(Method::GET, "/metrics", None, &[("authorization", &bearer)])
            .await;
        let text = String::from_utf8(text.bytes).unwrap();
        if text.contains("hywarp_clicks_lost_total 1\n") {
            assert!(text.contains("hywarp_redirects_total 1\n"), "{text}");
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    unreachable!("the lost click was never counted");
}

#[tokio::test]
async fn statistics_report_faults() {
    // Views let the link be read while one of the statistics queries
    // fails: the first lacks the day, the second the host. With no table
    // at all, even the link cannot be read.
    for view in [
        Some("CREATE VIEW link_clicks AS SELECT 0 AS link_id, 0 AS clicks WHERE 0"),
        Some(
            "CREATE VIEW link_clicks AS SELECT 0 AS link_id, 0 AS clicks, 0 AS day, 0 AS bot \
             WHERE 0",
        ),
        None,
    ] {
        let world = World::new().await;
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let id = link(&mut ada, mine, "Launch").await;
        world
            .t
            .db
            .execute_raw_for_tests("DROP TABLE link_clicks")
            .await;
        if let Some(view) = view {
            world.t.db.execute_raw_for_tests(view).await;
        }
        problem(
            &stats(&mut ada, id, "").await,
            StatusCode::INTERNAL_SERVER_ERROR,
        );
    }
}

fn pending(ready: &Ready, link_id: i64) -> crate::click_queue::Pending {
    crate::click_queue::Pending {
        ready: ready.clone(),
        link_id,
        at: START,
        host: String::new(),
        bot: false,
        detail: None,
    }
}

#[test]
fn only_now_and_then_is_a_loss_logged() {
    let logged: Vec<u64> = (1..=70)
        .filter(|n| crate::click_queue::should_log(*n))
        .collect();
    assert_eq!(logged, [1, 2, 4, 8, 16, 32, 64]);
    assert!(!crate::click_queue::should_log(0));
}

#[tokio::test]
async fn a_full_queue_drops_the_click_and_counts_it() {
    let world = World::new().await;
    let ready = world.app.ready_state().await.unwrap();
    let clicks = crate::click_queue::Clicks::new(
        world.app.inner.metrics.clone(),
        world.app.inner.runtime.random.clone(),
    );
    // A queue of one that nobody drains.
    let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
    assert!(clicks.sender.set(sender).is_ok());
    for link_id in 1..=4 {
        clicks.count(pending(&ready, link_id)).await;
    }
    // The first click fits; the other three were lost (the third silently,
    // see `only_now_and_then_is_a_loss_logged`).
    assert_eq!(world.app.inner.metrics.lock().await.click_lost(), 4);
    let first = receiver.recv().await;
    assert!(matches!(first, Some(Job::Click(pending)) if pending.link_id == 1));
    assert!(receiver.try_recv().is_err());
}

#[tokio::test]
async fn the_worker_records_what_is_queued_until_the_queue_closes() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let id = link(&mut ada, mine, "Launch").await;
    let ready = world.app.ready_state().await.unwrap();
    let (sender, receiver) = tokio::sync::mpsc::channel(4);
    for _ in 0..3 {
        sender.send(Job::Click(pending(&ready, id))).await.ok();
    }
    drop(sender);
    crate::click_queue::work(
        receiver,
        world.app.inner.metrics.clone(),
        world.app.inner.runtime.random.clone(),
    )
    .await;
    counted(&world, id, 3).await;
}

#[tokio::test]
async fn the_worker_goes_on_after_a_database_error() {
    let world = World::with_env(&[("METRICS_TOKEN", TOKEN)]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let id = link(&mut ada, mine, "Launch").await;
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE link_clicks RENAME TO link_clicks_away")
        .await;
    let answer = world.client().call(Method::GET, "/Launch", None).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    let bearer = format!("Bearer {TOKEN}");
    let mut scraper = world.client();
    let mut lost = false;
    for _ in 0..500 {
        let text = scraper
            .call_with(Method::GET, "/metrics", None, &[("authorization", &bearer)])
            .await;
        lost = String::from_utf8(text.bytes)
            .unwrap()
            .contains("hywarp_clicks_lost_total 1\n");
        if lost {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(lost, "the failed click was never counted as lost");
    // The database is back: the same worker records the next click.
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE link_clicks_away RENAME TO link_clicks")
        .await;
    let answer = world.client().call(Method::GET, "/Launch", None).await;
    assert_eq!(answer.status, StatusCode::FOUND);
    counted(&world, id, 1).await;
}
