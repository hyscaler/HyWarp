// SPDX-License-Identifier: AGPL-3.0-or-later

//! Abuse controls: blocked hosts and takedowns (docs/adr/0016-abuse-controls.md).

use super::links::{create, organization, personal};
use super::*;

const SHORT: &[(&str, &str)] = &[("SHORT_URL", "https://s.example")];

/// Every abuse route, with a body where it takes one.
fn routes() -> Vec<(Method, &'static str, Option<Value>)> {
    let host = Some(json!({"pattern": "evil.example"}));
    let takedown = Some(json!({"slug": "go", "reason": "phishing"}));
    vec![
        (Method::GET, "/api/v1/admin/blocked-hosts", None),
        (Method::POST, "/api/v1/admin/blocked-hosts", host),
        (Method::GET, "/api/v1/admin/blocked-hosts/deleted", None),
        (Method::DELETE, "/api/v1/admin/blocked-hosts/1", None),
        (Method::POST, "/api/v1/admin/blocked-hosts/1/restore", None),
        (Method::GET, "/api/v1/admin/blocked-hosts/1/history", None),
        (Method::GET, "/api/v1/admin/takedowns", None),
        (Method::POST, "/api/v1/admin/takedowns", takedown),
        (Method::GET, "/api/v1/admin/takedowns/lifted", None),
        (Method::DELETE, "/api/v1/admin/takedowns/1", None),
        (Method::POST, "/api/v1/admin/takedowns/1/restore", None),
        (Method::GET, "/api/v1/admin/takedowns/1/history", None),
    ]
}

#[tokio::test]
async fn only_site_admins_reach_the_abuse_routes() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut member, _) = world.signed_in("bob@example.com", Role::Member).await;
        let mine = personal(&mut member).await;
        let made = create(
            &mut member,
            mine,
            json!({"slug": "go", "target_url": "https://e.example"}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED);
        let mut anonymous = world.client();
        for (method, path, body) in routes() {
            let answer = member.call(method.clone(), path, body.clone()).await;
            problem(&answer, StatusCode::FORBIDDEN);
            assert_eq!(
                answer.json()["detail"],
                "Only admins can do that.",
                "{which} {path}"
            );
            problem(
                &anonymous.call(method, path, body).await,
                StatusCode::UNAUTHORIZED,
            );
        }
        // Nothing was changed by the refused calls.
        assert_eq!(world.t.db.blocked_hosts().await.unwrap(), [], "{which}");
        assert_eq!(world.t.db.takedowns().await.unwrap(), [], "{which}");
    }
}

/// The audit actions recorded so far, oldest first.
async fn actions(admin: &mut Client) -> Vec<(String, String)> {
    let audit = admin
        .call(Method::GET, "/api/v1/audit?per_page=100", None)
        .await
        .json();
    let mut actions: Vec<(String, String)> = audit["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["action"].as_str().unwrap().to_string(),
                e["target"].as_str().unwrap_or_default().to_string(),
            )
        })
        .filter(|(action, _)| {
            action.starts_with("blocked_host.") || action.starts_with("takedown.")
        })
        .collect();
    actions.reverse();
    actions
}

#[tokio::test]
async fn blocked_hosts() {
    for world in World::every_engine(SHORT).await {
        let which = world.engine();
        let (mut admin, admin_user) = world.signed_in("ada@example.com", Role::Admin).await;
        let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
        let mine = personal(&mut bob).await;
        let made = create(
            &mut bob,
            mine,
            json!({"slug": "go", "target_url": "https://a.evil.example/x"}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        let link_id = made.json()["id"].as_i64().unwrap();
        // The blocklist is loaded now, before anything is blocked.
        let mut visitor = world.client();
        assert_eq!(
            visitor.call(Method::GET, "/go", None).await.status,
            StatusCode::FOUND
        );

        // Checked and normalised.
        let path = "/api/v1/admin/blocked-hosts";
        let bad = admin
            .call(
                Method::POST,
                path,
                Some(json!({"pattern": "https://evil.example", "reason": "x".repeat(501)})),
            )
            .await;
        let errors = problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"].clone();
        assert!(
            errors["pattern"]
                .as_str()
                .unwrap()
                .starts_with("Enter a host name"),
            "{errors}"
        );
        assert_eq!(
            errors["reason"],
            "Enter a reason of at most 500 characters."
        );
        let added = admin
            .call(
                Method::POST,
                path,
                Some(json!({"pattern": " Evil.Example. ", "reason": " phishing "})),
            )
            .await;
        assert_eq!(
            added.status,
            StatusCode::CREATED,
            "{which} {:?}",
            added.json()
        );
        let evil = added.json();
        assert_eq!(evil["pattern"], "evil.example");
        assert_eq!(evil["reason"], "phishing");
        assert_eq!(evil["created_by"], admin_user.id);
        assert_eq!(evil["created_at"], START);
        assert_eq!(evil["deleted_at"], Value::Null);
        let evil_id = evil["id"].as_i64().unwrap();
        let twice = admin
            .call(Method::POST, path, Some(json!({"pattern": "evil.example"})))
            .await;
        problem(&twice, StatusCode::CONFLICT);
        let other = admin
            .call(Method::POST, path, Some(json!({"pattern": "bad.example"})))
            .await;
        assert_eq!(other.json()["reason"], "");
        let listed = admin.call(Method::GET, path, None).await.json();
        let patterns: Vec<&str> = listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["pattern"].as_str().unwrap())
            .collect();
        assert_eq!(patterns, ["bad.example", "evil.example"], "{which}");

        // A reason may be 500 characters long.
        let long = admin
            .call(
                Method::POST,
                path,
                Some(json!({"pattern": "long.example", "reason": "x".repeat(500)})),
            )
            .await;
        assert_eq!(long.status, StatusCode::CREATED, "{which}");

        // New and changed links may not point there, subdomains included.
        for target in ["https://evil.example", "http://deep.a.EVIL.example:8080/p"] {
            let refused = create(&mut bob, mine, json!({"target_url": target})).await;
            let json = problem(&refused, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(
                json["detail"], "This destination is blocked. Choose another.",
                "{which} {target}"
            );
            assert_eq!(
                json["errors"]["target_url"],
                "This destination is blocked. Choose another."
            );
        }
        // Other errors come first.
        let both = create(
            &mut bob,
            mine,
            json!({"slug": "a b", "target_url": "https://evil.example"}),
        )
        .await;
        assert_eq!(
            problem(&both, StatusCode::UNPROCESSABLE_ENTITY)["detail"],
            "Some fields need attention."
        );
        let fine = create(
            &mut bob,
            mine,
            json!({"slug": "fine", "target_url": "https://notevil.example"}),
        )
        .await;
        assert_eq!(fine.status, StatusCode::CREATED);
        let fine_id = fine.json()["id"].as_i64().unwrap();
        let link_path = format!("/api/v1/links/{fine_id}");
        let moved = bob
            .call(
                Method::PATCH,
                &link_path,
                Some(json!({"target_url": "https://evil.example/x"})),
            )
            .await;
        assert_eq!(
            problem(&moved, StatusCode::UNPROCESSABLE_ENTITY)["detail"],
            "This destination is blocked. Choose another."
        );
        // A change that leaves the target alone is fine.
        let renamed = bob
            .call(
                Method::PATCH,
                &format!("/api/v1/links/{link_id}"),
                Some(json!({"title": "t"})),
            )
            .await;
        assert_eq!(renamed.status, StatusCode::OK, "{which}");
        // Its status says why it answers 410; others stay active.
        assert_eq!(renamed.json()["status"], "blocked", "{which}");
        let listed = bob
            .call(
                Method::GET,
                &format!("/api/v1/workspaces/{mine}/links"),
                None,
            )
            .await
            .json();
        let statuses: Vec<(&str, &str)> = listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| (l["slug"].as_str().unwrap(), l["status"].as_str().unwrap()))
            .collect();
        assert_eq!(statuses, [("fine", "active"), ("go", "blocked")], "{which}");

        // A link made before answers 410 at once, on both hosts, without
        // its target.
        for (method, host, slug) in [
            (Method::GET, "127.0.0.1", "/go"),
            (Method::HEAD, "s.example", "/go"),
            (Method::GET, "s.example", "/go"),
            (Method::GET, "127.0.0.1", "/go+"),
            (Method::GET, "s.example", "/go+"),
            (Method::HEAD, "s.example", "/go+"),
        ] {
            let answer = visitor
                .call_with(method.clone(), slug, None, &[("host", host)])
                .await;
            assert_eq!(
                answer.status,
                StatusCode::GONE,
                "{which} {method} {host} {slug}"
            );
            assert!(answer.headers.get(header::LOCATION).is_none());
            assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
            assert_eq!(
                answer.header(header::CONTENT_TYPE),
                "text/html; charset=utf-8"
            );
            assert!(!String::from_utf8_lossy(&answer.bytes).contains("evil"));
        }
        let fine_answer = visitor.call(Method::GET, "/fine", None).await;
        assert_eq!(fine_answer.status, StatusCode::FOUND, "{which}");

        // Removed softly: the host is allowed again at once.
        let one = format!("{path}/{evil_id}");
        assert_eq!(
            admin.call(Method::DELETE, &one, None).await.status,
            StatusCode::NO_CONTENT
        );
        problem(
            &admin.call(Method::DELETE, &one, None).await,
            StatusCode::NOT_FOUND,
        );
        assert_eq!(
            visitor.call(Method::GET, "/go", None).await.status,
            StatusCode::FOUND,
            "{which}"
        );
        let preview = visitor.call(Method::GET, "/go+", None).await;
        assert_eq!(preview.status, StatusCode::OK, "{which}");
        assert!(String::from_utf8_lossy(&preview.bytes).contains("a.evil.example"));
        let deleted = admin
            .call(Method::GET, &format!("{path}/deleted"), None)
            .await
            .json();
        assert_eq!(deleted["items"][0]["id"], evil_id);
        assert_eq!(deleted["items"][0]["deleted_by"], admin_user.id);
        let again = admin
            .call(Method::POST, path, Some(json!({"pattern": "evil.example"})))
            .await;
        let again_id = again.json()["id"].as_i64().unwrap();
        problem(
            &admin
                .call(Method::POST, &format!("{one}/restore"), None)
                .await,
            StatusCode::CONFLICT,
        );
        admin
            .call(Method::DELETE, &format!("{path}/{again_id}"), None)
            .await;
        assert_eq!(
            visitor.call(Method::GET, "/go", None).await.status,
            StatusCode::FOUND
        );
        let restored = admin
            .call(Method::POST, &format!("{one}/restore"), None)
            .await;
        assert_eq!(restored.status, StatusCode::OK, "{which}");
        assert_eq!(restored.json()["deleted_at"], Value::Null);
        assert_eq!(
            visitor.call(Method::GET, "/go", None).await.status,
            StatusCode::GONE,
            "{which}"
        );
        problem(
            &admin
                .call(Method::POST, &format!("{one}/restore"), None)
                .await,
            StatusCode::NOT_FOUND,
        );

        let history = admin
            .call(Method::GET, &format!("{one}/history"), None)
            .await
            .json();
        let changes: Vec<&str> = history["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["change"].as_str().unwrap())
            .collect();
        assert_eq!(changes, ["created", "deleted", "restored"], "{which}");
        assert_eq!(history["items"][0]["pattern"], "evil.example");
        assert_eq!(history["items"][0]["reason"], "phishing");
        assert_eq!(history["items"][2]["version"], 3);
        assert_eq!(history["items"][2]["changed_by"], admin_user.id);
        assert_eq!(history["items"][2]["changed_at"], START);
        problem(
            &admin
                .call(Method::GET, &format!("{path}/999/history"), None)
                .await,
            StatusCode::NOT_FOUND,
        );

        let target = format!("blocked_host:{evil_id}");
        let audit = actions(&mut admin).await;
        assert!(
            audit.contains(&("blocked_host.created".into(), target.clone())),
            "{audit:?}"
        );
        assert!(
            audit.contains(&("blocked_host.deleted".into(), target.clone())),
            "{audit:?}"
        );
        assert!(
            audit.contains(&("blocked_host.restored".into(), target)),
            "{audit:?}"
        );
    }
}

#[tokio::test]
async fn takedowns() {
    for world in World::every_engine(SHORT).await {
        let which = world.engine();
        let (mut admin, admin_user) = world.signed_in("ada@example.com", Role::Admin).await;
        let (mut bob, bob_user) = world.signed_in("bob@example.com", Role::Member).await;
        let (mut carol, carol_user) = world.signed_in("carol@example.com", Role::Member).await;
        let (mut dave, dave_user) = world.signed_in("dave@example.com", Role::Member).await;
        let org = organization(
            &world,
            &[
                (&bob_user, "member"),
                (&carol_user, "admin"),
                (&dave_user, "member"),
            ],
        )
        .await;
        let made = create(
            &mut bob,
            org,
            json!({"slug": "go", "target_url": "https://e.example/x"}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        let link_id = made.json()["id"].as_i64().unwrap();
        assert_eq!(made.json()["takedown"], Value::Null);

        // Checked first.
        let path = "/api/v1/admin/takedowns";
        let bad = admin
            .call(
                Method::POST,
                path,
                Some(json!({"slug": "a b", "reason": " "})),
            )
            .await;
        let errors = problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"].clone();
        assert!(
            errors["slug"].as_str().unwrap().starts_with("Use 1 to"),
            "{errors}"
        );
        assert_eq!(
            errors["reason"],
            "Enter a reason of at most 500 characters."
        );
        let none = admin
            .call(
                Method::POST,
                path,
                Some(json!({"slug": "nothing", "reason": "r"})),
            )
            .await;
        assert_eq!(
            problem(&none, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["slug"],
            "No live link has this slug."
        );

        let down = admin
            .call(
                Method::POST,
                path,
                Some(json!({"slug": " go ", "reason": " phishing "})),
            )
            .await;
        assert_eq!(
            down.status,
            StatusCode::CREATED,
            "{which} {:?}",
            down.json()
        );
        let takedown = down.json();
        assert_eq!(takedown["slug"], "go");
        assert_eq!(takedown["link_id"], link_id);
        assert_eq!(takedown["target_url"], "https://e.example/x");
        assert_eq!(takedown["workspace_name"], "Acme");
        assert_eq!(takedown["reason"], "phishing");
        assert_eq!(takedown["created_by"], admin_user.id);
        assert_eq!(takedown["lifted_at"], Value::Null);
        let id = takedown["id"].as_i64().unwrap();
        problem(
            &admin
                .call(
                    Method::POST,
                    path,
                    Some(json!({"slug": "go", "reason": "again"})),
                )
                .await,
            StatusCode::CONFLICT,
        );
        let listed = admin.call(Method::GET, path, None).await.json();
        assert_eq!(listed["items"].as_array().unwrap().len(), 1, "{which}");
        assert_eq!(listed["items"][0]["id"], id);
        // The site admin still sees no link of the organization.
        problem(
            &admin
                .call(Method::GET, &format!("/api/v1/links/{link_id}"), None)
                .await,
            StatusCode::NOT_FOUND,
        );
        problem(
            &admin
                .call(
                    Method::GET,
                    &format!("/api/v1/workspaces/{org}/links"),
                    None,
                )
                .await,
            StatusCode::NOT_FOUND,
        );

        // 410 on both hosts, never the target.
        let mut visitor = world.client();
        for (method, host, slug) in [
            (Method::GET, "127.0.0.1", "/go"),
            (Method::HEAD, "127.0.0.1", "/go"),
            (Method::GET, "s.example", "/go"),
            (Method::GET, "127.0.0.1", "/go+"),
            (Method::GET, "s.example", "/go+"),
        ] {
            let answer = visitor
                .call_with(method.clone(), slug, None, &[("host", host)])
                .await;
            assert_eq!(
                answer.status,
                StatusCode::GONE,
                "{which} {method} {host} {slug}"
            );
            assert!(answer.headers.get(header::LOCATION).is_none());
            assert!(!String::from_utf8_lossy(&answer.bytes).contains("e.example"));
        }
        // Nothing was counted.
        assert_eq!(world.t.db.link(link_id).await.unwrap().unwrap().clicks, 0);

        // The creator and the organization's admins see the reason; other
        // members see that it is down.
        let link_path = format!("/api/v1/links/{link_id}");
        for (client, reason) in [
            (&mut bob, json!("phishing")),
            (&mut carol, json!("phishing")),
            (&mut dave, Value::Null),
        ] {
            let link = client.call(Method::GET, &link_path, None).await.json();
            assert_eq!(link["takedown"]["taken_down_at"], START, "{which}");
            assert_eq!(link["status"], "taken_down", "{which}");
            assert_eq!(link["takedown"]["reason"], reason, "{which}");
            let list = client
                .call(
                    Method::GET,
                    &format!("/api/v1/workspaces/{org}/links"),
                    None,
                )
                .await
                .json();
            assert_eq!(list["items"][0]["takedown"]["reason"], reason, "{which}");
        }
        // Nobody turns it back on: not by editing, deleting or restoring.
        for client in [&mut bob, &mut carol] {
            let edit = client
                .call(
                    Method::PATCH,
                    &link_path,
                    Some(json!({"target_url": "https://e.example/y"})),
                )
                .await;
            let detail = problem(&edit, StatusCode::CONFLICT)["detail"].clone();
            assert!(
                detail
                    .as_str()
                    .unwrap()
                    .starts_with("A site admin took this link down."),
                "{detail}"
            );
            problem(
                &client.call(Method::DELETE, &link_path, None).await,
                StatusCode::CONFLICT,
            );
        }
        problem(
            &dave
                .call(Method::PATCH, &link_path, Some(json!({"title": "x"})))
                .await,
            StatusCode::FORBIDDEN,
        );
        assert_eq!(
            visitor.call(Method::GET, "/go", None).await.status,
            StatusCode::GONE
        );

        // Lifted softly: the link redirects again.
        let one = format!("{path}/{id}");
        assert_eq!(
            admin.call(Method::DELETE, &one, None).await.status,
            StatusCode::NO_CONTENT
        );
        problem(
            &admin.call(Method::DELETE, &one, None).await,
            StatusCode::NOT_FOUND,
        );
        assert_eq!(
            visitor.call(Method::GET, "/go", None).await.status,
            StatusCode::FOUND,
            "{which}"
        );
        let shown = bob.call(Method::GET, &link_path, None).await.json();
        assert_eq!(shown["takedown"], Value::Null);
        let lifted = admin
            .call(Method::GET, &format!("{path}/lifted"), None)
            .await
            .json();
        assert_eq!(lifted["items"][0]["id"], id);
        assert_eq!(lifted["items"][0]["lifted_by"], admin_user.id);
        assert_eq!(lifted["items"][0]["lifted_at"], START);
        assert_eq!(
            admin.call(Method::GET, path, None).await.json()["items"],
            json!([])
        );

        // Restored, unless the link was taken down again since.
        let again = admin
            .call(
                Method::POST,
                path,
                Some(json!({"slug": "go", "reason": "again"})),
            )
            .await;
        let again_id = again.json()["id"].as_i64().unwrap();
        problem(
            &admin
                .call(Method::POST, &format!("{one}/restore"), None)
                .await,
            StatusCode::CONFLICT,
        );
        admin
            .call(Method::DELETE, &format!("{path}/{again_id}"), None)
            .await;
        let restored = admin
            .call(Method::POST, &format!("{one}/restore"), None)
            .await;
        assert_eq!(restored.status, StatusCode::OK, "{which}");
        assert_eq!(restored.json()["reason"], "phishing");
        assert_eq!(
            visitor.call(Method::GET, "/go", None).await.status,
            StatusCode::GONE,
            "{which}"
        );
        problem(
            &admin
                .call(Method::POST, &format!("{one}/restore"), None)
                .await,
            StatusCode::NOT_FOUND,
        );

        let history = admin
            .call(Method::GET, &format!("{one}/history"), None)
            .await
            .json();
        let changes: Vec<&str> = history["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["change"].as_str().unwrap())
            .collect();
        assert_eq!(changes, ["created", "lifted", "restored"], "{which}");
        let first = &history["items"][0];
        assert_eq!(
            (
                &first["slug"],
                &first["target_url"],
                &first["reason"],
                &first["link_id"]
            ),
            (
                &json!("go"),
                &json!("https://e.example/x"),
                &json!("phishing"),
                &json!(link_id)
            )
        );
        assert_eq!(history["items"][2]["version"], 3);
        assert_eq!(history["items"][2]["changed_by"], admin_user.id);
        assert_eq!(history["items"][2]["changed_at"], START);
        problem(
            &admin
                .call(Method::GET, &format!("{path}/999/history"), None)
                .await,
            StatusCode::NOT_FOUND,
        );

        let target = format!("takedown:{id}");
        let audit = actions(&mut admin).await;
        assert!(
            audit.contains(&("takedown.created".into(), target.clone())),
            "{audit:?}"
        );
        assert!(
            audit.contains(&("takedown.lifted".into(), target.clone())),
            "{audit:?}"
        );
        assert!(
            audit.contains(&("takedown.restored".into(), target)),
            "{audit:?}"
        );

        // A deleted link taken down meanwhile cannot be restored by its
        // workspace.
        admin.call(Method::DELETE, &one, None).await;
        assert_eq!(
            bob.call(Method::DELETE, &link_path, None).await.status,
            StatusCode::NO_CONTENT,
            "{which}"
        );
        let back = admin
            .call(Method::POST, &format!("{one}/restore"), None)
            .await;
        assert_eq!(back.status, StatusCode::OK, "{which}");
        let restore = bob
            .call(Method::POST, &format!("{link_path}/restore"), None)
            .await;
        let detail = problem(&restore, StatusCode::CONFLICT)["detail"].clone();
        assert!(
            detail
                .as_str()
                .unwrap()
                .starts_with("A site admin took this link down."),
            "{detail}"
        );
    }
}

/// A world with an admin, a blocked host in force and a removed one, and a
/// link taken down and one whose takedown is lifted.
async fn stocked() -> (World, Client) {
    let world = World::new().await;
    let (mut admin, user) = world.signed_in("ada@example.com", Role::Admin).await;
    let mine = personal(&mut admin).await;
    let db = &world.t.db;
    let change = hywarp_db::Change {
        at: START,
        by: Some(user.id),
    };
    // Straight into the database, so the blocklist is not loaded yet.
    for slug in ["down", "up"] {
        db.create_link(&hywarp_db::NewLink {
            workspace_id: mine,
            slug,
            target_url: "https://e.example",
            title: "",
            expires_at: None,
            disabled_at: None,
            mobile_only: false,
            tags: &[],
            change,
        })
        .await
        .unwrap();
    }
    db.create_blocked_host("live.example", "", &change)
        .await
        .unwrap();
    let gone = db
        .create_blocked_host("gone.example", "", &change)
        .await
        .unwrap();
    db.delete_blocked_host(gone.id, &change).await.unwrap();
    db.create_takedown("down", "r", &change)
        .await
        .unwrap()
        .unwrap();
    let lifted = db
        .create_takedown("up", "r", &change)
        .await
        .unwrap()
        .unwrap();
    db.lift_takedown(lifted.id, &change).await.unwrap();
    (world, admin)
}

/// A block whose request is dropped once the database has it still drops
/// the blocklist in memory, so the redirect stops.
#[tokio::test]
async fn a_dropped_block_request_still_stops_the_redirect() {
    let world = World::with_env(SHORT).await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let mine = personal(&mut admin).await;
    let made = create(
        &mut admin,
        mine,
        json!({"slug": "go", "target_url": "https://evil.example/x"}),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED);
    let mut visitor = world.client();
    assert_eq!(
        visitor.call(Method::GET, "/go", None).await.status,
        StatusCode::FOUND
    );
    // Held, so the cache cannot be dropped while the request runs.
    let held = world.app.inner.blocklist.read().await;
    let block = admin.call(
        Method::POST,
        "/api/v1/admin/blocked-hosts",
        Some(json!({"pattern": "evil.example"})),
    );
    tokio::select! {
        _ = block => unreachable!("the block finished while the cache was held"),
        () = async {
            while world.t.db.blocked_hosts().await.unwrap().is_empty() {
                tokio::task::yield_now().await;
            }
        } => {}
    }
    drop(held);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let status = visitor.call(Method::GET, "/go", None).await.status;
        if status == StatusCode::GONE {
            break;
        }
        assert_eq!(status, StatusCode::FOUND);
        assert!(tokio::time::Instant::now() < deadline, "still redirected");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

/// Requests that find no blocklist at the same time load it once.
#[tokio::test]
async fn concurrent_loads_share_one_blocklist() {
    let world = World::new().await;
    let ready = world.app.ready_state().await.unwrap();
    let held = world.app.inner.blocklist.write().await;
    let release = async move {
        tokio::task::yield_now().await;
        drop(held);
    };
    let (first, second, ()) = tokio::join!(
        crate::abuse::blocklist(&world.app, &ready),
        crate::abuse::blocklist(&world.app, &ready),
        release,
    );
    assert!(Arc::ptr_eq(&first.unwrap(), &second.unwrap()));
}

fn trigger(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
}

#[tokio::test]
async fn abuse_routes_failing_mid_request() {
    let poison_hosts = "UPDATE blocked_hosts SET created_at = 'poison'";
    let poison_takedowns = "UPDATE link_takedowns SET created_at = 'poison'";
    // IDs from `stocked`: blocked host 1 is in force, 2 removed; takedown 1
    // is in force, 2 lifted.
    let cases: Vec<(&'static str, Method, &str, Option<Value>)> = vec![
        (
            poison_hosts,
            Method::GET,
            "/api/v1/admin/blocked-hosts",
            None,
        ),
        (
            poison_hosts,
            Method::GET,
            "/api/v1/admin/blocked-hosts/deleted",
            None,
        ),
        (
            trigger("BEFORE INSERT ON blocked_hosts"),
            Method::POST,
            "/api/v1/admin/blocked-hosts",
            Some(json!({"pattern": "new.example"})),
        ),
        (
            trigger("BEFORE UPDATE ON blocked_hosts"),
            Method::DELETE,
            "/api/v1/admin/blocked-hosts/1",
            None,
        ),
        (
            trigger("BEFORE UPDATE ON blocked_hosts"),
            Method::POST,
            "/api/v1/admin/blocked-hosts/2/restore",
            None,
        ),
        (
            "UPDATE blocked_hosts_history SET changed_at = 'poison'",
            Method::GET,
            "/api/v1/admin/blocked-hosts/1/history",
            None,
        ),
        (
            poison_takedowns,
            Method::GET,
            "/api/v1/admin/takedowns",
            None,
        ),
        (
            poison_takedowns,
            Method::GET,
            "/api/v1/admin/takedowns/lifted",
            None,
        ),
        (
            trigger("BEFORE INSERT ON link_takedowns"),
            Method::POST,
            "/api/v1/admin/takedowns",
            Some(json!({"slug": "up", "reason": "r"})),
        ),
        (
            trigger("BEFORE UPDATE ON link_takedowns"),
            Method::DELETE,
            "/api/v1/admin/takedowns/1",
            None,
        ),
        (
            trigger("BEFORE UPDATE ON link_takedowns"),
            Method::POST,
            "/api/v1/admin/takedowns/2/restore",
            None,
        ),
        (
            "UPDATE link_takedowns_history SET changed_at = 'poison'",
            Method::GET,
            "/api/v1/admin/takedowns/1/history",
            None,
        ),
        // The blocklist cannot be loaded: no redirect, no new or changed
        // link.
        (poison_hosts, Method::GET, "/up", None),
        (
            poison_hosts,
            Method::POST,
            "/api/v1/workspaces/1/links",
            Some(json!({"target_url": "https://e.example"})),
        ),
        (
            poison_hosts,
            Method::PATCH,
            "/api/v1/links/2",
            Some(json!({"title": "t"})),
        ),
        // Nor can a link's status be shown.
        (
            poison_hosts,
            Method::GET,
            "/api/v1/workspaces/1/links",
            None,
        ),
        (poison_hosts, Method::GET, "/api/v1/links/2", None),
    ];
    for (fault, method, path, body) in cases {
        let (world, mut admin) = stocked().await;
        world.t.db.execute_raw_for_tests(fault).await;
        let answer = admin.call(method, path, body).await;
        assert_eq!(
            answer.status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{fault} {path}: {:?}",
            answer.json()
        );
    }
}
