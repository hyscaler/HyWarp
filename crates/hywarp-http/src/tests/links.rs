// SPDX-License-Identifier: AGPL-3.0-or-later

//! Workspaces, short links and the redirect.

use super::*;

/// The address links answer at in the test configuration.
const BASE: &str = "http://127.0.0.1:8080";

fn leak(sql: String) -> &'static str {
    sql.leak()
}

/// The caller's personal workspace.
pub(super) async fn personal(client: &mut Client) -> i64 {
    let answer = client.call(Method::GET, "/api/v1/workspaces", None).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    let json = answer.json();
    assert_eq!(json["items"][0]["kind"], "personal", "{json}");
    json["items"][0]["id"].as_i64().unwrap()
}

/// An organization with these members, inserted directly so the test
/// needs no owner flow.
pub(super) async fn organization(world: &World, members: &[(&hywarp_db::User, &str)]) -> i64 {
    world
        .t
        .db
        .execute_raw_for_tests(
            "INSERT INTO workspaces (kind, name, slug, created_at, updated_at) \
             VALUES ('organization', 'Acme', 'acme', 1, 1)",
        )
        .await;
    for (user, role) in members {
        world
            .t
            .db
            .execute_raw_for_tests(leak(format!(
                "INSERT INTO workspace_members (workspace_id, user_id, role, created_at, updated_at) \
                 SELECT id, {}, '{role}', 1, 1 FROM workspaces WHERE slug = 'acme'",
                user.id
            )))
            .await;
    }
    let (user, _) = members[0];
    world
        .t
        .db
        .workspaces(user.id)
        .await
        .unwrap()
        .into_iter()
        .find(|w| w.slug.as_deref() == Some("acme"))
        .unwrap()
        .id
}

pub(super) async fn create(client: &mut Client, workspace: i64, body: Value) -> Answer {
    client
        .call(
            Method::POST,
            &format!("/api/v1/workspaces/{workspace}/links"),
            Some(body),
        )
        .await
}

/// Creates a link and answers its ID.
pub(super) async fn link(client: &mut Client, workspace: i64, slug: &str) -> i64 {
    let answer = create(
        client,
        workspace,
        json!({"slug": slug, "target_url": "https://example.com/x"}),
    )
    .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    answer.json()["id"].as_i64().unwrap()
}

#[tokio::test]
async fn links_round_trip() {
    let world = World::new().await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let workspaces = ada.call(Method::GET, "/api/v1/workspaces", None).await;
    let items = &workspaces.json()["items"];
    assert_eq!(items.as_array().unwrap().len(), 1);
    assert_eq!(items[0]["name"], "Personal");
    assert_eq!(items[0]["role"], "owner");
    assert_eq!(items[0]["slug"], Value::Null);
    let mine = personal(&mut ada).await;

    let made = create(
        &mut ada,
        mine,
        json!({"slug": " Launch ", "target_url": " https://example.com/launch ", "title": " Launch post "}),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    let launch = made.json();
    assert_eq!(launch["slug"], "Launch");
    assert_eq!(launch["short_url"], format!("{BASE}/Launch"));
    assert_eq!(launch["target_url"], "https://example.com/launch");
    assert_eq!(launch["title"], "Launch post");
    assert_eq!(launch["workspace_id"], mine);
    assert_eq!(launch["created_by"], ada_user.id);
    assert_eq!(launch["created_at"], START);
    assert_eq!(launch["deleted_at"], Value::Null);
    let id = launch["id"].as_i64().unwrap();

    // Generated slugs, with no slug or an empty one.
    for body in [
        json!({"target_url": "https://example.com/a"}),
        json!({"target_url": "https://example.com/b", "slug": " "}),
    ] {
        let answer = create(&mut ada, mine, body).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
        let slug = answer.json()["slug"].as_str().unwrap().to_string();
        assert_eq!(slug.len(), hywarp_links::GENERATED_LEN, "{slug}");
        assert_eq!(answer.json()["title"], "");
    }

    // Lists: newest first, searched, paged.
    let path = format!("/api/v1/workspaces/{mine}/links");
    let all = ada.call(Method::GET, &path, None).await.json();
    assert_eq!(
        (all["total"].as_i64(), all["page"].as_i64()),
        (Some(3), Some(1))
    );
    assert_eq!(all["items"][2]["slug"], "Launch");
    let found = ada
        .call(Method::GET, &format!("{path}?q=LAUNCH%20post"), None)
        .await
        .json();
    assert_eq!(found["total"], 1);
    assert_eq!(found["items"][0]["id"], id);
    let paged = ada
        .call(Method::GET, &format!("{path}?page=2&per_page=2"), None)
        .await
        .json();
    assert_eq!(paged["items"].as_array().unwrap().len(), 1);
    assert_eq!(paged["per_page"], 2);

    let one = ada
        .call(Method::GET, &format!("/api/v1/links/{id}"), None)
        .await;
    assert_eq!(one.json()["slug"], "Launch");

    // The redirect, for GET and HEAD.
    for method in [Method::GET, Method::HEAD] {
        let answer = world.client().call(method, "/Launch", None).await;
        assert_eq!(answer.status, StatusCode::FOUND);
        assert_eq!(
            answer.header(header::LOCATION),
            "https://example.com/launch"
        );
        assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
    }
    // Slugs are case-sensitive; unknown slugs, reserved names, deeper
    // paths and other methods reach the frontend.
    for (method, path) in [
        (Method::GET, "/launch"),
        (Method::GET, "/dashboard"),
        (Method::GET, "/Launch/more"),
        (Method::POST, "/Launch"),
        (Method::GET, "/"),
    ] {
        let answer = world.client().call(method.clone(), path, None).await;
        assert_ne!(answer.status, StatusCode::FOUND, "{method} {path}");
        assert!(
            answer.header(header::LOCATION).is_empty(),
            "{method} {path}"
        );
    }

    // Updates: a field left out, or an empty slug, stays as it is.
    let link_path = format!("/api/v1/links/{id}");
    let updated = ada
        .call(
            Method::PATCH,
            &link_path,
            Some(json!({"target_url": "https://example.com/new", "slug": "", "title": ""})),
        )
        .await;
    assert_eq!(updated.status, StatusCode::OK, "{:?}", updated.json());
    let json = updated.json();
    assert_eq!(
        (&json["slug"], &json["target_url"], &json["title"]),
        (
            &json!("Launch"),
            &json!("https://example.com/new"),
            &json!("")
        )
    );
    let renamed = ada
        .call(Method::PATCH, &link_path, Some(json!({"slug": "go"})))
        .await;
    assert_eq!(renamed.json()["slug"], "go");
    let answer = world.client().call(Method::GET, "/go", None).await;
    assert_eq!(answer.header(header::LOCATION), "https://example.com/new");

    // A slug that is taken.
    link(&mut ada, mine, "taken").await;
    let clash = ada
        .call(Method::PATCH, &link_path, Some(json!({"slug": "taken"})))
        .await;
    let errors = &problem(&clash, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    assert_eq!(errors["slug"], "This slug is taken. Choose another.");
    let clash = create(
        &mut ada,
        mine,
        json!({"slug": "taken", "target_url": "https://example.com"}),
    )
    .await;
    problem(&clash, StatusCode::UNPROCESSABLE_ENTITY);

    // Deleting frees the slug; admins and owners see deleted links and
    // restore them.
    let gone = ada.call(Method::DELETE, &link_path, None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    for (method, path) in [
        (Method::GET, link_path.clone()),
        (Method::PATCH, link_path.clone()),
        (Method::DELETE, link_path.clone()),
    ] {
        let body = (method == Method::PATCH).then(|| json!({}));
        problem(&ada.call(method, &path, body).await, StatusCode::NOT_FOUND);
    }
    let answer = world.client().call(Method::GET, "/go", None).await;
    assert_ne!(answer.status, StatusCode::FOUND);
    let deleted = ada
        .call(Method::GET, &format!("{path}/deleted"), None)
        .await
        .json();
    assert_eq!(deleted["total"], 1);
    assert_eq!(deleted["items"][0]["deleted_by"], ada_user.id);
    let restored = ada
        .call(Method::POST, &format!("{link_path}/restore"), None)
        .await;
    assert_eq!(restored.status, StatusCode::OK, "{:?}", restored.json());
    assert_eq!(restored.json()["deleted_at"], Value::Null);
    problem(
        &ada.call(Method::POST, &format!("{link_path}/restore"), None)
            .await,
        StatusCode::NOT_FOUND,
    );

    // A restore whose slug someone took in the meantime.
    ada.call(Method::DELETE, &link_path, None).await;
    link(&mut ada, mine, "go").await;
    let answer = ada
        .call(Method::POST, &format!("{link_path}/restore"), None)
        .await;
    problem(&answer, StatusCode::CONFLICT);

    // Every change has a version.
    let history = ada
        .call(Method::GET, &format!("{link_path}/history"), None)
        .await
        .json();
    let changes: Vec<&str> = history["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["change"].as_str().unwrap())
        .collect();
    assert_eq!(
        changes,
        [
            "created", "updated", "updated", "deleted", "restored", "deleted"
        ]
    );
    assert_eq!(history["items"][0]["slug"], "Launch");
    assert_eq!(history["items"][0]["changed_by"], ada_user.id);
    problem(
        &ada.call(Method::GET, "/api/v1/links/999/history", None)
            .await,
        StatusCode::NOT_FOUND,
    );

    // Recorded in the audit log.
    let (mut admin, _) = world.signed_in("root@example.com", Role::Admin).await;
    let audit = admin.call(Method::GET, "/api/v1/audit", None).await.json();
    let actions: Vec<&str> = audit["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    for action in [
        "link.created",
        "link.updated",
        "link.deleted",
        "link.restored",
    ] {
        assert!(actions.contains(&action), "{action}: {actions:?}");
    }
}

#[tokio::test]
async fn links_are_checked() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let bad = create(
        &mut ada,
        mine,
        json!({"slug": "api", "target_url": "javascript:alert(1)", "title": "t".repeat(201)}),
    )
    .await;
    let errors = &problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    assert_eq!(errors["slug"], "This slug is reserved. Choose another.");
    assert_eq!(
        errors["target_url"],
        "The destination must start with http:// or https://."
    );
    assert_eq!(errors["title"], "Use at most 200 characters.");
    // The longest title fits.
    let longest = create(
        &mut ada,
        mine,
        json!({"target_url": "https://e.com", "title": "t".repeat(200)}),
    )
    .await;
    assert_eq!(longest.status, StatusCode::CREATED, "{:?}", longest.json());
    // A link to this service itself.
    let own = create(
        &mut ada,
        mine,
        json!({"target_url": format!("{BASE}/other")}),
    )
    .await;
    assert_eq!(
        problem(&own, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["target_url"],
        "The destination cannot point at this service. Use the address it leads to."
    );
    let id = link(&mut ada, mine, "ok").await;
    let bad = ada
        .call(
            Method::PATCH,
            &format!("/api/v1/links/{id}"),
            Some(json!({"slug": "a b", "target_url": "ftp://x"})),
        )
        .await;
    let errors = &problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    assert!(
        errors["slug"].is_string() && errors["target_url"].is_string(),
        "{errors}"
    );
    // Malformed bodies.
    let answer = create(&mut ada, mine, json!({"slug": "x"})).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    // Not signed in.
    let answer = world
        .client()
        .call(Method::GET, "/api/v1/workspaces", None)
        .await;
    problem(&answer, StatusCode::UNAUTHORIZED);
}

/// Another user's workspace, and its links, do not exist for a caller who
/// is not a member: site admins included.
#[tokio::test]
async fn other_workspaces_are_out_of_reach() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let id = link(&mut ada, mine, "secret").await;
    let gone = link(&mut ada, mine, "gone").await;
    ada.call(Method::DELETE, &format!("/api/v1/links/{gone}"), None)
        .await;
    for role in [Role::Member, Role::Admin] {
        let (mut other, _) = world
            .signed_in(&format!("{}@example.com", role.as_str()), role)
            .await;
        let calls: [(Method, String, Option<Value>); 8] = [
            (
                Method::GET,
                format!("/api/v1/workspaces/{mine}/links"),
                None,
            ),
            (
                Method::POST,
                format!("/api/v1/workspaces/{mine}/links"),
                Some(json!({"target_url": "https://e.com"})),
            ),
            (
                Method::GET,
                format!("/api/v1/workspaces/{mine}/links/deleted"),
                None,
            ),
            (Method::GET, format!("/api/v1/links/{id}"), None),
            (
                Method::PATCH,
                format!("/api/v1/links/{id}"),
                Some(json!({})),
            ),
            (Method::DELETE, format!("/api/v1/links/{id}"), None),
            (Method::POST, format!("/api/v1/links/{gone}/restore"), None),
            (Method::GET, format!("/api/v1/links/{id}/history"), None),
        ];
        for (method, path, body) in calls {
            let answer = other.call(method.clone(), &path, body).await;
            problem(&answer, StatusCode::NOT_FOUND);
        }
        // Their own list holds only their personal workspace.
        let theirs = other.call(Method::GET, "/api/v1/workspaces", None).await;
        assert_eq!(theirs.json()["items"].as_array().unwrap().len(), 1);
    }
}

/// What each organization role may do (ADR 0011).
#[tokio::test]
async fn organization_roles() {
    let world = World::new().await;
    let (mut owner, owner_user) = world.signed_in("owner@example.com", Role::Member).await;
    let (mut admin, admin_user) = world.signed_in("admin@example.com", Role::Member).await;
    let (mut member, member_user) = world.signed_in("member@example.com", Role::Member).await;
    let (mut viewer, viewer_user) = world.signed_in("viewer@example.com", Role::Member).await;
    let acme = organization(
        &world,
        &[
            (&owner_user, "owner"),
            (&admin_user, "admin"),
            (&member_user, "member"),
            (&viewer_user, "viewer"),
        ],
    )
    .await;
    let theirs = member.call(Method::GET, "/api/v1/workspaces", None).await;
    let items = &theirs.json()["items"];
    assert_eq!(items[1]["kind"], "organization");
    assert_eq!(items[1]["slug"], "acme");
    assert_eq!(items[1]["role"], "member");

    let by_owner = link(&mut owner, acme, "owners").await;
    let by_member = link(&mut member, acme, "members").await;

    // Viewers read, and nothing else.
    let list = viewer
        .call(
            Method::GET,
            &format!("/api/v1/workspaces/{acme}/links"),
            None,
        )
        .await;
    assert_eq!(list.json()["total"], 2);
    let made = create(&mut viewer, acme, json!({"target_url": "https://e.com"})).await;
    assert_eq!(
        problem(&made, StatusCode::FORBIDDEN)["detail"],
        "Viewers cannot create links."
    );
    let history = viewer
        .call(
            Method::GET,
            &format!("/api/v1/links/{by_owner}/history"),
            None,
        )
        .await;
    assert_eq!(history.status, StatusCode::OK);

    // Members change their own links only.
    for (who, id, allowed) in [
        ("viewer", by_member, false),
        ("member", by_owner, false),
        ("member", by_member, true),
        ("admin", by_member, true),
        ("owner", by_member, true),
    ] {
        let client = match who {
            "viewer" => &mut viewer,
            "member" => &mut member,
            "admin" => &mut admin,
            _ => &mut owner,
        };
        let answer = client
            .call(
                Method::PATCH,
                &format!("/api/v1/links/{id}"),
                Some(json!({"title": "changed"})),
            )
            .await;
        if allowed {
            assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
        } else {
            assert_eq!(
                problem(&answer, StatusCode::FORBIDDEN)["detail"],
                "You can change only the links you created."
            );
            let answer = client
                .call(Method::DELETE, &format!("/api/v1/links/{id}"), None)
                .await;
            problem(&answer, StatusCode::FORBIDDEN);
        }
    }

    // Deleted links: listed for admins and owners; restored by the
    // creator, an admin or an owner.
    let deleted_path = format!("/api/v1/workspaces/{acme}/links/deleted");
    assert_eq!(
        member
            .call(Method::DELETE, &format!("/api/v1/links/{by_member}"), None)
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    for client in [&mut member, &mut viewer] {
        let answer = client.call(Method::GET, &deleted_path, None).await;
        problem(&answer, StatusCode::FORBIDDEN);
    }
    let listed = admin.call(Method::GET, &deleted_path, None).await;
    assert_eq!(listed.json()["total"], 1);
    // Paged like every list.
    owner
        .call(Method::DELETE, &format!("/api/v1/links/{by_owner}"), None)
        .await;
    let second = admin
        .call(
            Method::GET,
            &format!("{deleted_path}?page=2&per_page=1"),
            None,
        )
        .await
        .json();
    assert_eq!(
        (second["total"].as_i64(), second["page"].as_i64()),
        (Some(2), Some(2))
    );
    // Deleted at the same moment: the newer link comes first.
    assert_eq!(second["items"][0]["id"], by_owner);
    let past_the_end = admin
        .call(
            Method::GET,
            &format!("{deleted_path}?page=2&per_page=2"),
            None,
        )
        .await
        .json();
    assert_eq!(past_the_end["items"], json!([]));
    let restore = format!("/api/v1/links/{by_member}/restore");
    problem(
        &viewer.call(Method::POST, &restore, None).await,
        StatusCode::FORBIDDEN,
    );
    let answer = member.call(Method::POST, &restore, None).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
}

/// Scripts create links with an API token.
#[tokio::test]
async fn links_from_an_api_token() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let token = ada
        .call(
            Method::POST,
            "/api/v1/me/tokens",
            Some(json!({"name": "ci"})),
        )
        .await
        .json()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let bearer = format!("Bearer {token}");
    let mut script = world.client();
    let answer = script
        .call_with(
            Method::POST,
            &format!("/api/v1/workspaces/{mine}/links"),
            Some(json!({"slug": "from-ci", "target_url": "https://e.com/ci"})),
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
}

/// A user's creations within an hour are limited, by session and API token
/// together, to exactly `LINK_CREATE_PER_HOUR`.
#[tokio::test]
async fn link_creation_is_limited_per_user() {
    let world = World::with_env(&[("LINK_CREATE_PER_HOUR", "3")]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let bobs = personal(&mut bob).await;
    let token = ada
        .call(
            Method::POST,
            "/api/v1/me/tokens",
            Some(json!({"name": "ci"})),
        )
        .await
        .json()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let bearer = format!("Bearer {token}");
    let mut script = world.client();
    let path = format!("/api/v1/workspaces/{mine}/links");
    link(&mut ada, mine, "one").await;
    world.clock.advance(1);
    link(&mut ada, mine, "two").await;
    let third = script
        .call_with(
            Method::POST,
            &path,
            Some(json!({"slug": "three", "target_url": "https://e.com/3"})),
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(third.status, StatusCode::CREATED, "{:?}", third.json());
    // The fourth, by session or token, is refused until the first leaves
    // the hour: it was made a second ago.
    let body = json!({"slug": "four", "target_url": "https://e.com/4"});
    let refused = ada.call(Method::POST, &path, Some(body.clone())).await;
    problem(&refused, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.header(header::RETRY_AFTER), "3599");
    let refused = script
        .call_with(
            Method::POST,
            &path,
            Some(body.clone()),
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    // Others, and everything but creating, are not limited.
    link(&mut bob, bobs, "bobs").await;
    let listed = ada.call(Method::GET, &path, None).await;
    assert_eq!(listed.status, StatusCode::OK);
    // One second short of the hour, and exactly at it.
    world.clock.advance(3598);
    let refused = ada.call(Method::POST, &path, Some(body.clone())).await;
    problem(&refused, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.header(header::RETRY_AFTER), "1");
    world.clock.advance(1);
    let made = ada.call(Method::POST, &path, Some(body)).await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
}

#[tokio::test]
async fn generated_slugs_need_randomness() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    // Every generated slug is the same: the first is free, the next
    // attempts all collide.
    world.clock.fix_randomness();
    let first = create(&mut ada, mine, json!({"target_url": "https://e.com"})).await;
    assert_eq!(first.json()["slug"], "2222222");
    let second = create(&mut ada, mine, json!({"target_url": "https://e.com"})).await;
    problem(&second, StatusCode::INTERNAL_SERVER_ERROR);
    world.clock.break_randomness();
    let third = create(&mut ada, mine, json!({"target_url": "https://e.com"})).await;
    problem(&third, StatusCode::INTERNAL_SERVER_ERROR);
    // A slug of one's own needs none.
    let own = create(
        &mut ada,
        mine,
        json!({"slug": "mine", "target_url": "https://e.com"}),
    )
    .await;
    assert_eq!(own.status, StatusCode::CREATED);
}

/// With `SHORT_URL`, links are addressed there and the short host answers
/// redirects and `/healthz` only (ADR 0014).
#[tokio::test]
async fn the_short_host_only_redirects() {
    let world = World::with_env(&[("SHORT_URL", "https://s.example")]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let made = create(
        &mut ada,
        mine,
        json!({"slug": "go", "target_url": "https://example.com/go"}),
    )
    .await;
    assert_eq!(made.json()["short_url"], "https://s.example/go");

    // Targets may not point at either host.
    for target in ["https://s.example/x", "http://127.0.0.1:8080/x"] {
        let answer = create(&mut ada, mine, json!({"target_url": target})).await;
        let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            json["errors"]["target_url"],
            "The destination cannot point at this service. Use the address it leads to.",
            "{target}"
        );
    }

    let on = |host: &'static str| [("host", host)];
    // Case, a port and a trailing dot do not matter.
    for host in ["s.example", "S.EXAMPLE:443", "s.example."] {
        for method in [Method::GET, Method::HEAD] {
            let answer = world
                .client()
                .call_with(method, "/go", None, &on(host))
                .await;
            assert_eq!(answer.status, StatusCode::FOUND, "{host}");
            assert_eq!(answer.header(header::LOCATION), "https://example.com/go");
        }
    }
    // HTTP/2 sends the host as the URI's authority.
    let answer = world
        .client()
        .call(Method::GET, "http://s.example/go", None)
        .await;
    assert_eq!(answer.status, StatusCode::FOUND);

    let health = world
        .client()
        .call_with(Method::GET, "/healthz", None, &on("s.example"))
        .await;
    assert_eq!(health.status, StatusCode::OK);

    // A slug that is no link is not found, as on the dashboard host.
    for path in ["/unknown", "/Go", "/unknown+"] {
        let answer = world
            .client()
            .call_with(Method::GET, path, None, &on("s.example"))
            .await;
        assert_no_link(&answer, path);
    }
    // Nothing else is there: no frontend, API, assets or metrics, and no
    // other method.
    for (method, path) in [
        (Method::GET, "/"),
        (Method::GET, "/sign-in"),
        (Method::GET, "/readyz"),
        (Method::GET, "/metrics"),
        (Method::GET, "/api/v1/auth/session"),
        (Method::GET, "/assets/app.js"),
        (Method::GET, "/go/more"),
        (Method::POST, "/go"),
        (Method::POST, "/api/v1/auth/login"),
        (Method::DELETE, "/healthz"),
    ] {
        let answer = world
            .client()
            .call_with(method.clone(), path, None, &on("s.example"))
            .await;
        problem(&answer, StatusCode::NOT_FOUND);
        assert!(
            answer.header(header::SET_COOKIE).is_empty(),
            "{method} {path}"
        );
    }

    // The dashboard host, and any host that is not the short one, work as
    // before, redirects included.
    for host in ["127.0.0.1:8080", "other.example"] {
        let answer = world
            .client()
            .call_with(Method::GET, "/go", None, &on(host))
            .await;
        assert_eq!(answer.status, StatusCode::FOUND, "{host}");
        let answer = world
            .client()
            .call_with(Method::GET, "/", None, &on(host))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{host}");
        let answer = world
            .client()
            .call_with(Method::GET, "/api/v1/auth/session", None, &on(host))
            .await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{host}");
    }
}

#[tokio::test]
async fn no_redirects_before_setup() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::setup(
        dir.path().into(),
        HashMap::new(),
        "secret".into(),
        Runtime::system(),
    );
    let answer = Client::new(router(app))
        .call(Method::GET, "/abc", None)
        .await;
    assert_eq!(answer.status, StatusCode::OK);
}

/// The small page of a slug that is no live link: `404`, never cached,
/// and nothing about why.
pub(super) fn assert_no_link(answer: &Answer, what: &str) {
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{what}");
    assert!(answer.header(header::LOCATION).is_empty(), "{what}");
    assert!(answer.header(header::SET_COOKIE).is_empty(), "{what}");
    assert_eq!(answer.header(header::CACHE_CONTROL), "no-store", "{what}");
    assert_eq!(
        answer.header(header::CONTENT_TYPE),
        "text/html; charset=utf-8",
        "{what}"
    );
    assert!(
        answer
            .header(header::CONTENT_SECURITY_POLICY)
            .starts_with("default-src 'none'; style-src 'unsafe-inline';"),
        "{what}"
    );
    let page = String::from_utf8_lossy(&answer.bytes);
    assert!(
        answer.bytes.is_empty() || page.contains("<main>\n<h1>There is no link here</h1>"),
        "{what}: {page}"
    );
    assert!(!page.contains("example.com"), "{what}");
}

/// A path that could be a slug but is no live link answers `404` with a
/// small page, so link checkers and crawlers see it is not there; the
/// frontend's own routes, reserved names all, keep their `200`.
#[tokio::test]
async fn an_unknown_slug_is_not_found() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let id = link(&mut ada, mine, "go").await;
    ada.call(Method::DELETE, &format!("/api/v1/links/{id}"), None)
        .await;
    for method in [Method::GET, Method::HEAD] {
        for path in [
            "/nothing-here",
            "/nothing-here+",
            "/Launch_2",
            "/go",
            "/go+",
        ] {
            let answer = world.client().call(method.clone(), path, None).await;
            assert_no_link(&answer, &format!("{method} {path}"));
        }
    }
    let index = hywarp_web::index();
    for path in [
        "/",
        "/links",
        "/users",
        "/Users",
        "/dashboard",
        "/admin/blocked-hosts",
        "/admin/takedowns",
        "/organizations/7",
        "/settings/account",
        "/sign-in",
        "/installation/step-1",
        "/404",
        "/nothing-here/",
        "/nothing-here/more",
    ] {
        let answer = world.client().call(Method::GET, path, None).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}");
        assert_eq!(answer.header(header::ETAG), index.etag, "{path}");
    }
}

/// Every first path segment of a frontend route is reserved, so no route
/// of the frontend is ever answered as an unknown slug, and no embedded
/// file at the top is named like a slug.
#[test]
fn frontend_routes_are_reserved() {
    fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            if path.is_dir() {
                // `(auth)` groups and `_authenticated` layouts add no
                // segment of their own.
                if name.starts_with('(') || name.starts_with('_') {
                    walk(&path, found);
                } else {
                    found.push(name);
                }
            } else {
                let stem = name.split('.').next().unwrap().to_string();
                if !["index", "route", "__root"].contains(&stem.as_str()) {
                    found.push(stem);
                }
            }
        }
    }
    let routes = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../frontend/src/routes");
    let mut first = Vec::new();
    walk(&routes, &mut first);
    assert!(first.contains(&"links".to_string()), "{first:?}");
    for segment in &first {
        assert!(
            hywarp_links::is_reserved(segment),
            "{segment} is not reserved"
        );
    }
    for asset in hywarp_web::ASSETS {
        assert!(
            hywarp_links::check_slug(asset.path).is_err(),
            "{} is named like a slug",
            asset.path
        );
    }
}

/// A fault in the middle of a request answers `500`, or `404` when the row
/// was skipped by the time the write ran.
#[tokio::test]
async fn faults() {
    const DROP_MEMBERS: &str = "DROP TABLE workspace_members";
    const POISON_LINKS: &str = "UPDATE links SET created_at = 'poison'";
    const IGNORE_UPDATES: &str =
        "CREATE TRIGGER f BEFORE UPDATE ON links BEGIN SELECT RAISE(IGNORE); END";
    const FAIL_INSERTS: &str =
        "CREATE TRIGGER f BEFORE INSERT ON links BEGIN SELECT RAISE(ABORT, 'fault'); END";
    const FAIL_UPDATES: &str =
        "CREATE TRIGGER f BEFORE UPDATE ON links BEGIN SELECT RAISE(ABORT, 'fault'); END";
    const DROP_HISTORY: &str = "DROP TABLE links_history";
    const DROP_LINKS: &str = "DROP TABLE links";
    const BAD_TARGET: &str = "UPDATE links SET target_url = 'https://e.com/a' || char(10) || 'b'";
    // The fault, then the call, and what it answers.
    let cases: [(&str, Method, &str, Option<Value>, StatusCode); 15] = [
        (
            DROP_MEMBERS,
            Method::GET,
            "/api/v1/workspaces",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_MEMBERS,
            Method::GET,
            "/api/v1/workspaces/{w}/links",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_MEMBERS,
            Method::GET,
            "/api/v1/links/{l}",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_MEMBERS,
            Method::GET,
            "/api/v1/links/{l}/history",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_LINKS,
            Method::GET,
            "/api/v1/workspaces/{w}/links",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_LINKS,
            Method::GET,
            "/api/v1/workspaces/{w}/links/deleted",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_LINKS,
            Method::GET,
            "/api/v1/links/{l}",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_LINKS,
            Method::GET,
            "/api/v1/links/{l}/history",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_HISTORY,
            Method::GET,
            "/api/v1/links/{l}/history",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            FAIL_INSERTS,
            Method::POST,
            "/api/v1/workspaces/{w}/links",
            Some(json!({"target_url": "https://e.com"})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            FAIL_UPDATES,
            Method::PATCH,
            "/api/v1/links/{l}",
            Some(json!({"title": "x"})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            FAIL_UPDATES,
            Method::DELETE,
            "/api/v1/links/{l}",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            FAIL_UPDATES,
            Method::POST,
            "/api/v1/links/{d}/restore",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_LINKS,
            Method::GET,
            "/live",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            BAD_TARGET,
            Method::GET,
            "/live",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    let ignored: [(Method, &str, Option<Value>); 3] = [
        (
            Method::PATCH,
            "/api/v1/links/{l}",
            Some(json!({"title": "x"})),
        ),
        (Method::DELETE, "/api/v1/links/{l}", None),
        (Method::POST, "/api/v1/links/{d}/restore", None),
    ];
    let runs =
        cases
            .into_iter()
            .chain(ignored.into_iter().map(|(method, path, body)| {
                (IGNORE_UPDATES, method, path, body, StatusCode::NOT_FOUND)
            }));
    for (fault, method, path, body, status) in runs {
        let world = World::new().await;
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let live = link(&mut ada, mine, "live").await;
        let gone = link(&mut ada, mine, "gone").await;
        ada.call(Method::DELETE, &format!("/api/v1/links/{gone}"), None)
            .await;
        world.t.db.execute_raw_for_tests(fault).await;
        let path = path
            .replace("{w}", &mine.to_string())
            .replace("{l}", &live.to_string())
            .replace("{d}", &gone.to_string());
        let answer = ada.call(method.clone(), &path, body).await;
        assert_eq!(answer.status, status, "{fault}: {method} {path}");
    }
}

async fn qr(client: &mut Client, id: i64) -> Answer {
    client
        .call(Method::GET, &format!("/api/v1/links/{id}/qr.svg"), None)
        .await
}

/// The QR code is an SVG of the link's short URL, with locked down headers,
/// for every member; the short host, when set, is what it encodes.
#[tokio::test]
async fn a_link_has_a_qr_code_of_its_short_url() {
    for (env, base) in [
        (&[][..], BASE),
        (
            &[("SHORT_URL", "https://s.example")][..],
            "https://s.example",
        ),
    ] {
        let world = World::with_env(env).await;
        let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
        let (mut bob, bob_user) = world.signed_in("bob@example.com", Role::Member).await;
        let org = organization(&world, &[(&ada_user, "owner"), (&bob_user, "viewer")]).await;
        let id = link(&mut ada, org, "team").await;

        // Every member gets it, a viewer too.
        for client in [&mut ada, &mut bob] {
            let answer = qr(client, id).await;
            assert_eq!(answer.status, StatusCode::OK);
            assert_eq!(answer.header(header::CONTENT_TYPE), "image/svg+xml");
            assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
            assert_eq!(answer.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
            assert_eq!(
                answer.header(header::CONTENT_SECURITY_POLICY),
                "default-src 'none'; sandbox"
            );
            let expected = crate::qr::svg(&format!("{base}/team")).unwrap();
            assert_eq!(String::from_utf8(answer.bytes).unwrap(), expected);
        }
        assert_ne!(
            crate::qr::svg(&format!("{base}/other")).unwrap(),
            crate::qr::svg(&format!("{base}/team")).unwrap()
        );
    }
}

/// Others get a `404` as if there were no such link, a site admin too, and
/// so does a deleted link; a visitor not signed in gets `401`.
#[tokio::test]
async fn the_qr_code_follows_the_link_authorization() {
    let world = World::new().await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut eve, _) = world.signed_in("eve@example.com", Role::Admin).await;
    let org = organization(&world, &[(&ada_user, "owner")]).await;
    let id = link(&mut ada, org, "team").await;

    problem(&qr(&mut eve, id).await, StatusCode::NOT_FOUND);
    problem(&qr(&mut ada, id + 100).await, StatusCode::NOT_FOUND);
    problem(&qr(&mut world.client(), id).await, StatusCode::UNAUTHORIZED);
    let gone = ada
        .call(Method::DELETE, &format!("/api/v1/links/{id}"), None)
        .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    let answer = qr(&mut ada, id).await;
    problem(&answer, StatusCode::NOT_FOUND);
    // Errors keep the API's own headers.
    assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
}

/// What a link that expired or was disabled answers: `410` with a page
/// that never names the target.
pub(super) fn assert_gone(answer: &Answer, what: &str) {
    assert_eq!(answer.status, StatusCode::GONE, "{what}");
    assert!(answer.header(header::LOCATION).is_empty(), "{what}");
    assert_eq!(answer.header(header::CACHE_CONTROL), "no-store", "{what}");
    assert_eq!(
        answer.header(header::CONTENT_TYPE),
        "text/html; charset=utf-8",
        "{what}"
    );
    let page = String::from_utf8_lossy(&answer.bytes);
    assert!(
        answer.bytes.is_empty() || page.contains("no longer available"),
        "{what}"
    );
    assert!(!page.contains("example.com"), "{what}");
    assert_page_style(&page, what);
}

/// The preview and `410` pages: sized for phones, with a dark theme, and
/// styled inline only.
pub(super) fn assert_page_style(page: &str, what: &str) {
    if page.is_empty() {
        return;
    }
    assert!(
        page.contains("content=\"width=device-width, initial-scale=1\""),
        "{what}"
    );
    assert!(
        page.contains("@media (prefers-color-scheme:dark)"),
        "{what}"
    );
    assert!(page.contains("<main>"), "{what}");
    assert!(!page.contains(" style=\""), "{what}");
    assert!(!page.contains("<link"), "{what}");
}

#[tokio::test]
async fn links_expire_and_are_disabled() {
    let world = World::with_env(&[("SHORT_URL", "https://s.example")]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;

    // An expiry must be in the future.
    for expires_at in [START - 1, START] {
        let answer = create(
            &mut ada,
            mine,
            json!({"slug": "go", "target_url": "https://example.com/x", "expires_at": expires_at}),
        )
        .await;
        let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json["errors"]["expires_at"], "Choose a time in the future.");
    }
    let made = create(
        &mut ada,
        mine,
        json!({"slug": "go", "target_url": "https://example.com/x", "expires_at": START + 100}),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    let json = made.json();
    assert_eq!(
        (&json["expires_at"], &json["disabled"], &json["status"]),
        (&json!(START + 100), &json!(false), &json!("active"))
    );
    let id = json["id"].as_i64().unwrap();
    let path = format!("/api/v1/links/{id}");
    let plain = link(&mut ada, mine, "plain").await;
    let one = ada
        .call(Method::GET, &format!("/api/v1/links/{plain}"), None)
        .await
        .json();
    assert_eq!(
        (&one["expires_at"], &one["disabled"], &one["status"]),
        (&Value::Null, &json!(false), &json!("active"))
    );

    // A link can start disabled.
    let made = create(
        &mut ada,
        mine,
        json!({"slug": "off", "target_url": "https://example.com/z", "disabled": true}),
    )
    .await;
    assert_eq!(made.json()["status"], "disabled", "{:?}", made.json());
    assert_eq!(made.json()["expires_at"], Value::Null);

    // It redirects until the second it expires at, on both hosts.
    let short: &'static [(&'static str, &'static str)] = &[("host", "s.example")];
    let visit = |method: Method, headers: &'static [(&'static str, &'static str)]| {
        let mut visitor = world.client();
        async move { visitor.call_with(method, "/go", None, headers).await }
    };
    world.clock.advance(99);
    for method in [Method::GET, Method::HEAD] {
        assert_eq!(visit(method.clone(), &[]).await.status, StatusCode::FOUND);
        assert_eq!(visit(method, short).await.status, StatusCode::FOUND);
    }
    world.clock.advance(1);
    for method in [Method::GET, Method::HEAD] {
        assert_gone(&visit(method.clone(), &[]).await, "main host");
        assert_gone(&visit(method, short).await, "short host");
    }
    let expired = ada.call(Method::GET, &path, None).await.json();
    assert_eq!(expired["status"], "expired");
    let listed = ada
        .call(
            Method::GET,
            &format!("/api/v1/workspaces/{mine}/links?q=go"),
            None,
        )
        .await
        .json();
    assert_eq!(listed["items"][0]["status"], "expired");
    // Its slug stays taken.
    let clash = create(
        &mut ada,
        mine,
        json!({"slug": "go", "target_url": "https://example.com/y"}),
    )
    .await;
    problem(&clash, StatusCode::UNPROCESSABLE_ENTITY);

    // Other fields can change while the expiry stays as it is; a new
    // expiry must be in the future.
    let renamed = ada
        .call(
            Method::PATCH,
            &path,
            Some(json!({"title": "old", "expires_at": START + 100})),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{:?}", renamed.json());
    assert_eq!(renamed.json()["status"], "expired");
    let past = ada
        .call(
            Method::PATCH,
            &path,
            Some(json!({"expires_at": START + 50})),
        )
        .await;
    let json = problem(&past, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["errors"]["expires_at"], "Choose a time in the future.");
    let extended = ada
        .call(
            Method::PATCH,
            &path,
            Some(json!({"expires_at": START + 500})),
        )
        .await;
    assert_eq!(extended.json()["status"], "active");
    assert_eq!(visit(Method::GET, &[]).await.status, StatusCode::FOUND);

    // Disabling beats the expiry; the expiry stays; enabling undoes it.
    let off = ada
        .call(Method::PATCH, &path, Some(json!({"disabled": true})))
        .await;
    let json = off.json();
    assert_eq!(
        (&json["disabled"], &json["status"], &json["expires_at"]),
        (&json!(true), &json!("disabled"), &json!(START + 500))
    );
    assert_gone(&visit(Method::GET, &[]).await, "disabled");
    assert_gone(&visit(Method::HEAD, short).await, "disabled, short");
    let on = ada
        .call(
            Method::PATCH,
            &path,
            Some(json!({"disabled": false, "expires_at": null})),
        )
        .await;
    let json = on.json();
    assert_eq!(
        (&json["disabled"], &json["status"], &json["expires_at"]),
        (&json!(false), &json!("active"), &Value::Null)
    );
    assert_eq!(visit(Method::GET, &[]).await.status, StatusCode::FOUND);

    // A link that is gone counts no click.
    ada.call(Method::PATCH, &path, Some(json!({"disabled": true})))
        .await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let before = world.t.db.link(id).await.unwrap().unwrap().clicks;
    visit(Method::GET, &[]).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(world.t.db.link(id).await.unwrap().unwrap().clicks, before);

    // History keeps both fields.
    let history = ada
        .call(Method::GET, &format!("{path}/history"), None)
        .await
        .json();
    let kept: Vec<(Value, Value)> = history["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["expires_at"].clone(), v["disabled"].clone()))
        .collect();
    assert_eq!(kept.first(), Some(&(json!(START + 100), json!(false))));
    assert_eq!(kept.last(), Some(&(Value::Null, json!(true))));
    // A restore keeps both fields as they were.
    ada.call(Method::DELETE, &path, None).await;
    let restored = ada
        .call(Method::POST, &format!("{path}/restore"), None)
        .await;
    assert_eq!(restored.json()["status"], "disabled");
}

#[tokio::test]
async fn only_those_who_may_edit_disable_a_link() {
    let world = World::new().await;
    let (mut owner, owner_user) = world.signed_in("owner@example.com", Role::Member).await;
    let (mut member, member_user) = world.signed_in("member@example.com", Role::Member).await;
    let (mut other, other_user) = world.signed_in("other@example.com", Role::Member).await;
    let (mut viewer, viewer_user) = world.signed_in("viewer@example.com", Role::Member).await;
    let acme = organization(
        &world,
        &[
            (&owner_user, "owner"),
            (&member_user, "member"),
            (&other_user, "member"),
            (&viewer_user, "viewer"),
        ],
    )
    .await;
    let id = link(&mut member, acme, "mine").await;
    let path = format!("/api/v1/links/{id}");
    for client in [&mut other, &mut viewer] {
        let body = json!({"disabled": true, "expires_at": START + 10});
        let answer = client.call(Method::PATCH, &path, Some(body)).await;
        problem(&answer, StatusCode::FORBIDDEN);
    }
    let visited = world.client().call(Method::GET, "/mine", None).await;
    assert_eq!(visited.status, StatusCode::FOUND);
    for client in [&mut member, &mut owner] {
        let answer = client
            .call(Method::PATCH, &path, Some(json!({"disabled": true})))
            .await;
        assert_eq!(answer.json()["status"], "disabled");
        client
            .call(Method::PATCH, &path, Some(json!({"disabled": false})))
            .await;
    }
}

#[tokio::test]
async fn a_link_has_a_preview_page() {
    let token = "a metrics token of thirty-two chars";
    let world =
        World::with_env(&[("SHORT_URL", "https://s.example"), ("METRICS_TOKEN", token)]).await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let org = organization(&world, &[(&ada_user, "owner")]).await;
    link(&mut ada, org, "team").await;
    let made = create(
        &mut ada,
        mine,
        json!({
            "slug": "go",
            "target_url": "https://example.com/a?x=1&y=2",
            "title": "Tom & <b>Jerry</b> \"'",
            "expires_at": START + 100,
        }),
    )
    .await;
    let id = made.json()["id"].as_i64().unwrap();
    let bare = create(
        &mut ada,
        mine,
        json!({"slug": "bare", "target_url": "https://example.com/b"}),
    )
    .await
    .json()["id"]
        .as_i64()
        .unwrap();
    let short: &'static [(&'static str, &'static str)] = &[("host", "s.example")];

    for headers in [&[][..], short] {
        for method in [Method::GET, Method::HEAD] {
            let answer = world
                .client()
                .call_with(method.clone(), "/go+", None, headers)
                .await;
            assert_eq!(answer.status, StatusCode::OK);
            assert!(answer.header(header::LOCATION).is_empty());
            assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
            assert_eq!(answer.header(header::REFERRER_POLICY), "no-referrer");
            assert_eq!(
                answer.header(header::CONTENT_TYPE),
                "text/html; charset=utf-8"
            );
            let policy = answer.header(header::CONTENT_SECURITY_POLICY);
            assert!(policy.contains("default-src 'none'"), "{policy}");
            assert!(!policy.contains("script-src"), "{policy}");
            if method == Method::GET {
                let page = String::from_utf8_lossy(&answer.bytes);
                assert!(page.contains("https://example.com/a?x=1&amp;y=2"), "{page}");
                assert!(
                    page.contains("<h1>Tom &amp; &lt;b&gt;Jerry&lt;/b&gt; &quot;&#39;</h1>"),
                    "{page}"
                );
                // A personal workspace is not named to visitors.
                assert!(!page.contains("Shared in"), "{page}");
                assert!(page.contains(">Continue to this address</a>"), "{page}");
                assert_page_style(&page, "preview");
                assert!(!page.contains("<script"), "{page}");
                assert!(!page.contains("<b>"), "{page}");
            }
        }
    }
    // An organization's link names the organization, escaped.
    let answer = world.client().call(Method::GET, "/team+", None).await;
    assert_eq!(answer.status, StatusCode::OK);
    let page = String::from_utf8_lossy(&answer.bytes);
    assert!(page.contains("Shared in Acme"), "{page}");

    // A link without a title has no heading.
    let answer = world.client().call(Method::GET, "/bare+", None).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(!String::from_utf8_lossy(&answer.bytes).contains("<h1>"));

    // Nothing is counted: no click, no redirect.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(world.t.db.link(id).await.unwrap().unwrap().clicks, 0);
    let bearer = format!("Bearer {token}");
    let text = world
        .client()
        .call_with(Method::GET, "/metrics", None, &[("authorization", &bearer)])
        .await;
    let text = String::from_utf8(text.bytes).unwrap();
    assert!(text.contains("hywarp_redirects_total 0\n"), "{text}");

    // Unknown slugs, reserved names and other shapes are what they are
    // without the `+`: an unknown slug is no link on either host; the rest
    // is the frontend on the main host, `404` on the short host.
    for headers in [&[][..], short] {
        let answer = world
            .client()
            .call_with(Method::GET, "/nobody+", None, headers)
            .await;
        assert_no_link(&answer, "/nobody+");
    }
    for path in ["/api+", "/+", "/go++", "/go+/x", "/g+o", "/go%2B"] {
        let main = world.client().call(Method::GET, path, None).await;
        assert!(
            !String::from_utf8_lossy(&main.bytes).contains("Continue"),
            "{path}"
        );
        assert!(
            !main
                .header(header::CONTENT_SECURITY_POLICY)
                .contains("default-src 'none'"),
            "{path}"
        );
        let other = world
            .client()
            .call_with(Method::GET, path, None, short)
            .await;
        problem(&other, StatusCode::NOT_FOUND);
    }
    // Only reads.
    let answer = world
        .client()
        .call_with(Method::POST, "/go+", None, short)
        .await;
    problem(&answer, StatusCode::NOT_FOUND);

    // An expired or a disabled link answers as its redirect does.
    let off = ada
        .call(
            Method::PATCH,
            &format!("/api/v1/links/{bare}"),
            Some(json!({"disabled": true})),
        )
        .await;
    assert_eq!(off.status, StatusCode::OK);
    assert_gone(
        &world.client().call(Method::GET, "/bare+", None).await,
        "disabled",
    );
    world.clock.advance(100);
    for headers in [&[][..], short] {
        let answer = world
            .client()
            .call_with(Method::GET, "/go+", None, headers)
            .await;
        assert_gone(&answer, "expired");
    }

    // A deleted link is unknown again.
    let deleted = ada
        .call(Method::DELETE, &format!("/api/v1/links/{id}"), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let answer = world
        .client()
        .call_with(Method::GET, "/go+", None, short)
        .await;
    assert_no_link(&answer, "deleted");
}
