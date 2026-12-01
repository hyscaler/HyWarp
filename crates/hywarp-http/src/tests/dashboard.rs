// SPDX-License-Identifier: AGPL-3.0-or-later

//! A workspace's dashboard figures (docs/API.md).

use hywarp_db::{Click, NewVisit};

use super::links::{link, organization, personal};
use super::*;

/// One UTC day in seconds.
const DAY: i64 = 86_400;

/// Counts a click on `link`, `days_ago` days before now.
async fn click(world: &World, link: i64, days_ago: i64, bot: bool) {
    world
        .t
        .db
        .record_click(&Click {
            link_id: link,
            at: START - days_ago * DAY,
            referrer_host: "",
            bot,
        })
        .await
        .unwrap();
}

/// Keeps a click row of a visitor at `ip` on `link`, `days_ago` days ago.
async fn visit(world: &World, link: i64, days_ago: i64, ip: &str, bot: bool) {
    placed(world, link, days_ago, ip, bot, "").await;
}

/// [`visit`] from `country`.
async fn placed(world: &World, link: i64, days_ago: i64, ip: &str, bot: bool, country: &str) {
    world
        .t
        .db
        .record_visit(&NewVisit {
            link_id: link,
            at: START - days_ago * DAY,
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
            visitor: "",
        })
        .await
        .unwrap();
}

async fn summary(client: &mut Client, workspace: i64, query: &str) -> Answer {
    client
        .call(
            Method::GET,
            &format!("/api/v1/workspaces/{workspace}/summary{query}"),
            None,
        )
        .await
}

#[tokio::test]
async fn a_workspace_sums_its_links() {
    let world = World::with_env(&[("SHORT_URL", "https://s.example")]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;

    // A new workspace: nothing yet.
    let json = summary(&mut ada, mine, "").await.json();
    assert_eq!(
        json,
        json!({
            "workspace_id": mine,
            "link_base": "https://s.example",
            "links": 0,
            "from": "2023-10-16",
            "to": "2023-11-14",
            "range_clicks": 0,
            "range_bots": 0,
            "previous_clicks": 0,
            "previous_bots": 0,
            "series": json["series"].clone(),
            "top_links": [],
            "visitors": null,
            "countries": null,
        })
    );
    let series = json["series"].as_array().unwrap();
    assert_eq!(series.len(), 30);
    assert_eq!(
        series[0],
        json!({"day": "2023-10-16", "clicks": 0, "bots": 0})
    );
    assert_eq!(
        series[29],
        json!({"day": "2023-11-14", "clicks": 0, "bots": 0})
    );

    let launch = link(&mut ada, mine, "launch").await;
    let notes = link(&mut ada, mine, "notes").await;
    let quiet = link(&mut ada, mine, "quiet").await;
    let gone = link(&mut ada, mine, "gone").await;
    for (link, days_ago, bot) in [
        (launch, 0, false),
        (launch, 0, true),
        (launch, 6, false),
        (notes, 1, false),
        (notes, 6, false),
        (notes, 6, false),
        // The week before the last seven days.
        (launch, 7, false),
        (notes, 13, true),
        // Before that: in neither.
        (quiet, 14, false),
        // A deleted link's clicks count for the workspace.
        (gone, 2, false),
    ] {
        click(&world, link, days_ago, bot).await;
    }
    let deleted = ada
        .call(Method::DELETE, &format!("/api/v1/links/{gone}"), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);

    let json = summary(&mut ada, mine, "?days=7").await.json();
    assert_eq!(json["links"], 3);
    assert_eq!(json["from"], "2023-11-08");
    assert_eq!(json["to"], "2023-11-14");
    assert_eq!(json["range_clicks"], 7);
    assert_eq!(json["range_bots"], 1);
    assert_eq!(json["previous_clicks"], 2);
    assert_eq!(json["previous_bots"], 1);
    let series = json["series"].as_array().unwrap();
    assert_eq!(series.len(), 7);
    assert_eq!(
        series[0],
        json!({"day": "2023-11-08", "clicks": 3, "bots": 0})
    );
    assert_eq!(
        series[6],
        json!({"day": "2023-11-14", "clicks": 2, "bots": 1})
    );
    // Live links only, most clicks first; the newest wins a tie.
    assert_eq!(
        json["top_links"],
        json!([
            {"id": notes, "slug": "notes", "short_url": "https://s.example/notes", "title": "", "clicks": 3},
            {"id": launch, "slug": "launch", "short_url": "https://s.example/launch", "title": "", "clicks": 3},
        ])
    );

    // Out of range values are clamped: one day at least, 366 at most.
    let json = summary(&mut ada, mine, "?days=0").await.json();
    assert_eq!(
        (json["from"].clone(), json["to"].clone()),
        (json!("2023-11-14"), json!("2023-11-14"))
    );
    assert_eq!(json["range_clicks"], 2);
    assert_eq!(json["previous_clicks"], 1);
    assert_eq!(json["previous_bots"], 0);
    let json = summary(&mut ada, mine, "?days=999").await.json();
    assert_eq!(json["series"].as_array().unwrap().len(), 366);
    assert_eq!(json["from"], "2022-11-14");
    assert_eq!(json["range_clicks"], 10);
    assert_eq!(json["range_bots"], 2);
    let json = summary(&mut ada, mine, "?days=14").await.json();
    assert_eq!(json["range_clicks"], 9);
    assert_eq!(json["previous_clicks"], 1);

    // Not a number: `400`.
    assert_eq!(
        summary(&mut ada, mine, "?days=many").await.status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn only_members_see_it() {
    let world = World::new().await;
    let ada = world.user("ada@example.com", Role::Member).await;
    let bob = world.user("bob@example.com", Role::Member).await;
    let org = organization(&world, &[(&ada, "owner"), (&bob, "viewer")]).await;
    let mut ada_client = world.client();
    let answer = ada_client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            Some(json!({"email": "ada@example.com", "password": PASSWORD})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let launch = link(&mut ada_client, org, "launch").await;
    click(&world, launch, 0, false).await;

    // A viewer sees it.
    let mut bob_client = world.client();
    bob_client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            Some(json!({"email": "bob@example.com", "password": PASSWORD})),
        )
        .await;
    let json = summary(&mut bob_client, org, "").await.json();
    assert_eq!(json["links"], 1);
    assert_eq!(json["range_clicks"], 1);
    assert_eq!(json["link_base"], "http://127.0.0.1:8080");

    // Nobody else, a site admin included, and no workspace that is not there.
    let (mut admin, _) = world.signed_in("root@example.com", Role::Admin).await;
    let (mut eve, _) = world.signed_in("eve@example.com", Role::Member).await;
    for client in [&mut admin, &mut eve] {
        problem(&summary(client, org, "").await, StatusCode::NOT_FOUND);
    }
    problem(
        &summary(&mut ada_client, 99_999, "").await,
        StatusCode::NOT_FOUND,
    );
    // Not signed in.
    let mut nobody = world.client();
    problem(
        &summary(&mut nobody, org, "").await,
        StatusCode::UNAUTHORIZED,
    );
}

#[tokio::test]
async fn visitors_with_detailed_analytics() {
    let world = World::with_env(&[("ANALYTICS_DETAILED", "true")]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let launch = link(&mut ada, mine, "launch").await;
    let notes = link(&mut ada, mine, "notes").await;
    for (link, days_ago, ip, bot) in [
        (launch, 0, "203.0.113.1", false),
        (notes, 0, "203.0.113.1", false),
        (notes, 3, "203.0.113.2", false),
        (notes, 3, "203.0.113.3", true),
        (notes, 40, "203.0.113.4", false),
    ] {
        visit(&world, link, days_ago, ip, bot).await;
    }
    let json = summary(&mut ada, mine, "").await.json();
    assert_eq!(json["visitors"], 2);
    // No GeoIP database: no countries.
    assert_eq!(json["countries"], Value::Null);
    assert_eq!(
        summary(&mut ada, mine, "?days=1").await.json()["visitors"],
        1
    );
}

#[tokio::test]
async fn countries_with_a_geoip_database() {
    let world = World::with_env(&[
        ("ANALYTICS_DETAILED", "true"),
        ("GEOIP_DATABASE", "city.mmdb"),
    ])
    .await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let launch = link(&mut ada, mine, "launch").await;
    let notes = link(&mut ada, mine, "notes").await;
    for (link, days_ago, bot, country) in [
        (launch, 0, false, "IN"),
        (notes, 1, false, "IN"),
        (notes, 1, false, "DE"),
        (notes, 1, true, "US"),
        (notes, 40, false, "FR"),
    ] {
        placed(&world, link, days_ago, "203.0.113.1", bot, country).await;
    }
    let json = summary(&mut ada, mine, "").await.json();
    assert_eq!(
        json["countries"],
        json!([{"name": "IN", "clicks": 2}, {"name": "DE", "clicks": 1}])
    );
    assert_eq!(
        summary(&mut ada, mine, "?days=1").await.json()["countries"],
        json!([{"name": "IN", "clicks": 1}])
    );
    // Its statement failing is a server error.
    world
        .t
        .db
        .execute_raw_for_tests("UPDATE link_visits SET country = x'00ff'")
        .await;
    problem(
        &summary(&mut ada, mine, "").await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
}

#[tokio::test]
async fn faults_are_reported() {
    let world = World::with_env(&[("ANALYTICS_DETAILED", "true")]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let launch = link(&mut ada, mine, "launch").await;
    click(&world, launch, 0, false).await;
    let db = &world.t.db;
    // Each statement in turn: the count of links, the clicks per day, the
    // top links and the visitors.
    for (break_it, mend) in [
        (
            "ALTER TABLE links RENAME TO links_away",
            "ALTER TABLE links_away RENAME TO links",
        ),
        (
            "ALTER TABLE link_clicks RENAME TO link_clicks_away",
            "ALTER TABLE link_clicks_away RENAME TO link_clicks",
        ),
        (
            "UPDATE links SET title = x'00ff'",
            "UPDATE links SET title = ''",
        ),
        (
            "ALTER TABLE link_visits RENAME TO link_visits_away",
            "ALTER TABLE link_visits_away RENAME TO link_visits",
        ),
    ] {
        db.execute_raw_for_tests(break_it).await;
        problem(
            &summary(&mut ada, mine, "").await,
            StatusCode::INTERNAL_SERVER_ERROR,
        );
        db.execute_raw_for_tests(mend).await;
    }
    assert_eq!(summary(&mut ada, mine, "").await.status, StatusCode::OK);
}
