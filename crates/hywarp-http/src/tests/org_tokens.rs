// SPDX-License-Identifier: AGPL-3.0-or-later

//! API tokens that belong to an organization, each role against each
//! action, and each token against every family of routes, on every engine
//! (docs/adr/0026-organization-tokens.md).

use super::link_defaults::{Team, at, join};
use super::organizations::create;
use super::*;

async fn make(client: &mut Client, org: i64, body: Value) -> Answer {
    client
        .call(Method::POST, &at(org, "/tokens"), Some(body))
        .await
}

/// A new token of `org` in `role`, made by `client`: its ID and secret.
pub(super) async fn token(client: &mut Client, org: i64, role: &str) -> (i64, String) {
    let made = make(
        client,
        org,
        json!({"name": format!("{role} script"), "role": role}),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    let json = made.json();
    (
        json["id"].as_i64().unwrap(),
        json["token"].as_str().unwrap().to_string(),
    )
}

/// What `secret` is answered on `method path`, with no cookie.
pub(super) async fn with(
    world: &World,
    secret: &str,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> Answer {
    let bearer = format!("Bearer {secret}");
    world
        .client()
        .call_with(method, path, body, &[("authorization", &bearer)])
        .await
}

#[tokio::test]
async fn each_role_against_the_token_routes() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let mut team = Team::new(&world).await;
        let org = team.org;
        let ok = [true, true, false, false, false, false];
        let refused = [
            StatusCode::OK,
            StatusCode::OK,
            StatusCode::FORBIDDEN,
            StatusCode::FORBIDDEN,
            StatusCode::NOT_FOUND,
            StatusCode::NOT_FOUND,
        ];
        let (_, spare) = token(&mut team.owner, org, "viewer").await;
        for (((who, client), allowed), status) in team.clients().into_iter().zip(ok).zip(refused) {
            let listed = client.call(Method::GET, &at(org, "/tokens"), None).await;
            assert_eq!(listed.status, status, "{which} {who}");
            let made = make(client, org, json!({"name": "Deploy", "role": "admin"})).await;
            let expected = if allowed { StatusCode::CREATED } else { status };
            assert_eq!(made.status, expected, "{which} {who}: {:?}", made.json());
            let id = if allowed {
                made.json()["id"].as_i64().unwrap()
            } else {
                1
            };
            let revoked = client
                .call(Method::DELETE, &at(org, &format!("/tokens/{id}")), None)
                .await;
            let expected = if allowed {
                StatusCode::NO_CONTENT
            } else {
                status
            };
            assert_eq!(revoked.status, expected, "{which} {who}");
        }
        // Lists show what admins need, never the secret or its hash.
        let listed = team
            .owner
            .call(Method::GET, &at(org, "/tokens"), None)
            .await;
        let items = listed.json()["items"].as_array().unwrap().clone();
        assert_eq!(items.len(), 1, "{which}");
        let mut keys: Vec<&str> = items[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "created_at",
                "created_by",
                "expires_at",
                "id",
                "last_used_at",
                "name",
                "prefix",
                "role",
                "workspace_id"
            ],
            "{which}"
        );
        assert_eq!(
            items[0]["prefix"],
            spare.chars().take(16).collect::<String>()
        );
        // Revoked once; another organization's or a revoked token is 404.
        let other = create(&mut team.owner, "Other").await;
        let id = items[0]["id"].as_i64().unwrap();
        let elsewhere = team
            .owner
            .call(Method::DELETE, &at(other, &format!("/tokens/{id}")), None)
            .await;
        assert_eq!(elsewhere.status, StatusCode::NOT_FOUND, "{which}");
        let first = team
            .owner
            .call(Method::DELETE, &at(org, &format!("/tokens/{id}")), None)
            .await;
        assert_eq!(first.status, StatusCode::NO_CONTENT, "{which}");
        let again = team
            .owner
            .call(Method::DELETE, &at(org, &format!("/tokens/{id}")), None)
            .await;
        assert_eq!(again.status, StatusCode::NOT_FOUND, "{which}");
        // The activity names each token.
        let activity = team
            .owner
            .call(Method::GET, &at(org, "/activity?per_page=100"), None)
            .await;
        let tokens: Vec<(String, String)> = activity.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["action"].as_str().unwrap().starts_with("org_token."))
            .map(|e| {
                (
                    e["action"].as_str().unwrap().to_string(),
                    e["detail"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        assert_eq!(tokens.len(), 6, "{which}: {tokens:?}");
        assert_eq!(
            tokens[0],
            ("org_token.revoked".to_string(), "viewer script".to_string()),
            "{which}"
        );
    }
}

#[tokio::test]
async fn tokens_are_checked_when_made() {
    let world = World::new().await;
    let (mut owner, owner_user) = world.signed_in("owner@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    for (body, field) in [
        (json!({"name": "Deploy", "role": "owner"}), "role"),
        (json!({"name": "Deploy", "role": "boss"}), "role"),
        (json!({"name": " ", "role": "member"}), "name"),
        (
            json!({"name": "Deploy", "role": "member", "expires_in_days": 0}),
            "expires_in_days",
        ),
        (
            json!({"name": "Deploy", "role": "member", "expires_in_days": 3651}),
            "expires_in_days",
        ),
    ] {
        let answer = make(&mut owner, org, body.clone()).await;
        let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(json["errors"][field].is_string(), "{body}: {json}");
    }
    let made = make(
        &mut owner,
        org,
        json!({"name": "Deploy", "role": "viewer", "expires_in_days": 2}),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED);
    let json = made.json();
    let secret = json["token"].as_str().unwrap().to_string();
    assert!(secret.starts_with("hywarp-org_"), "{secret}");
    assert_eq!(json["role"], "viewer");
    assert_eq!(json["created_by"], owner_user.id);
    assert_eq!(json["expires_at"], START + 2 * 86_400);
    // Only the hash is kept.
    let stored = world
        .t
        .db
        .text_for_tests("SELECT token_hash FROM organization_tokens")
        .await
        .unwrap();
    assert_eq!(stored, hywarp_auth::token_hash(&secret));
    // A personal token cannot make one: only a session can.
    let personal = owner
        .call(
            Method::POST,
            "/api/v1/me/tokens",
            Some(json!({"name": "Mine"})),
        )
        .await;
    let mine = personal.json()["token"].as_str().unwrap().to_string();
    let answer = with(
        &world,
        &mine,
        Method::POST,
        &at(org, "/tokens"),
        Some(json!({"name": "Deploy", "role": "member"})),
    )
    .await;
    problem(&answer, StatusCode::FORBIDDEN);
    // Expired at its time.
    let path = format!("/api/v1/workspaces/{org}/links");
    world.clock.advance(2 * 86_400 - 1);
    assert_eq!(
        with(&world, &secret, Method::GET, &path, None).await.status,
        StatusCode::OK
    );
    world.clock.advance(1);
    let answer = with(&world, &secret, Method::GET, &path, None).await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
}

/// The status of each route family for a token, in this order.
const FAMILIES: [&str; 33] = [
    "list links",
    "create link",
    "get link",
    "change own link",
    "change a person's link",
    "delete own link",
    "restore own link",
    "deleted links",
    "link history",
    "stats",
    "analytics",
    "qr",
    "export",
    "import",
    "list tags",
    "create tag",
    "rename tag",
    "another organization's links",
    "another organization's link",
    "a personal workspace's links",
    "workspaces",
    "organization",
    "organization members",
    "organization activity",
    "link defaults",
    "token list",
    "token create",
    "session",
    "me",
    "personal tokens",
    "users",
    "audit",
    "admin",
];

#[tokio::test]
async fn each_token_against_each_route_family() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let mut team = Team::new(&world).await;
        let org = team.org;
        let other = create(&mut team.outsider, "Other").await;
        let links = format!("/api/v1/workspaces/{org}/links");
        let new_link = |slug: &str| json!({"target_url": "https://e.com", "slug": slug});
        let theirs = team
            .outsider
            .call(
                Method::POST,
                &format!("/api/v1/workspaces/{other}/links"),
                Some(new_link("theirs")),
            )
            .await;
        let theirs = theirs.json()["id"].as_i64().unwrap();
        let personal = team
            .owner
            .call(Method::GET, "/api/v1/workspaces", None)
            .await;
        let personal = personal.json()["items"][0]["id"].as_i64().unwrap();
        let tag = team
            .owner
            .call(
                Method::POST,
                &format!("/api/v1/workspaces/{org}/tags"),
                Some(json!({"name": "launch"})),
            )
            .await;
        let tag = tag.json()["id"].as_i64().unwrap();
        let (ok, made, gone, no, hidden, out) = (
            StatusCode::OK,
            StatusCode::CREATED,
            StatusCode::NO_CONTENT,
            StatusCode::FORBIDDEN,
            StatusCode::NOT_FOUND,
            StatusCode::UNAUTHORIZED,
        );
        // Rows: admin, member, viewer, in the order of FAMILIES.
        let expected: [(&str, [StatusCode; 33]); 3] = [
            (
                "admin",
                [
                    ok, made, ok, ok, ok, gone, ok, ok, ok, ok, ok, ok, ok, made, ok, made, ok,
                    hidden, hidden, hidden, no, no, no, no, no, no, no, out, no, no, no, no, no,
                ],
            ),
            (
                "member",
                [
                    ok, made, ok, ok, no, gone, ok, no, ok, ok, ok, ok, ok, made, ok, made, no,
                    hidden, hidden, hidden, no, no, no, no, no, no, no, out, no, no, no, no, no,
                ],
            ),
            (
                "viewer",
                [
                    ok, no, ok, no, no, no, hidden, no, ok, ok, ok, ok, ok, no, ok, no, no, hidden,
                    hidden, hidden, no, no, no, no, no, no, no, out, no, no, no, no, no,
                ],
            ),
        ];
        for (role, statuses) in expected {
            let (_, secret) = token(&mut team.owner, org, role).await;
            let person = team
                .owner
                .call(Method::POST, &links, Some(new_link(&format!("p-{role}"))))
                .await;
            let person = person.json()["id"].as_i64().unwrap();
            // The token's own link, made by the token when it may, else by
            // the owner.
            let own = with(
                &world,
                &secret,
                Method::POST,
                &links,
                Some(new_link(&format!("t-{role}"))),
            )
            .await;
            let own = if own.status == made {
                own.json()["id"].as_i64().unwrap()
            } else {
                person
            };
            let link = |rest: &str| format!("/api/v1/links/{own}{rest}");
            let csv = format!("/api/v1/workspaces/{org}/links.csv");
            let mut seen = Vec::new();
            let mut call = async |method: Method, path: &str, body: Option<Value>| {
                seen.push(with(&world, &secret, method, path, body).await.status);
            };
            call(Method::GET, &links, None).await;
            call(Method::POST, &links, Some(new_link(""))).await;
            call(Method::GET, &link(""), None).await;
            call(Method::PATCH, &link(""), Some(json!({"title": "Mine"}))).await;
            call(
                Method::PATCH,
                &format!("/api/v1/links/{person}"),
                Some(json!({"title": "Theirs"})),
            )
            .await;
            call(Method::DELETE, &link(""), None).await;
            call(Method::POST, &link("/restore"), None).await;
            call(Method::GET, &format!("{links}/deleted"), None).await;
            call(Method::GET, &link("/history"), None).await;
            call(Method::GET, &link("/stats"), None).await;
            call(Method::GET, &link("/analytics"), None).await;
            call(Method::GET, &link("/qr.svg"), None).await;
            call(Method::GET, &csv, None).await;
            let bearer = format!("Bearer {secret}");
            let imported = world
                .client()
                .send(
                    Method::POST,
                    &csv,
                    Some(("text/csv", b"target_url\nhttps://e.com\n".to_vec())),
                    &[("authorization", &bearer)],
                )
                .await;
            seen.push(imported.status);
            let mut call = async |method: Method, path: &str, body: Option<Value>| {
                seen.push(with(&world, &secret, method, path, body).await.status);
            };
            call(Method::GET, &format!("/api/v1/workspaces/{org}/tags"), None).await;
            call(
                Method::POST,
                &format!("/api/v1/workspaces/{org}/tags"),
                Some(json!({"name": format!("by-{role}")})),
            )
            .await;
            call(
                Method::PATCH,
                &format!("/api/v1/tags/{tag}"),
                Some(json!({"name": format!("launch-{role}")})),
            )
            .await;
            call(
                Method::GET,
                &format!("/api/v1/workspaces/{other}/links"),
                None,
            )
            .await;
            call(Method::GET, &format!("/api/v1/links/{theirs}"), None).await;
            call(
                Method::GET,
                &format!("/api/v1/workspaces/{personal}/links"),
                None,
            )
            .await;
            call(Method::GET, "/api/v1/workspaces", None).await;
            call(Method::GET, &at(org, ""), None).await;
            call(Method::GET, &at(org, "/members"), None).await;
            call(Method::GET, &at(org, "/activity"), None).await;
            call(
                Method::PUT,
                &at(org, "/link-defaults"),
                Some(json!({"expiry_days": null, "mobile_only": false, "members_custom_slugs": true})),
            )
            .await;
            call(Method::GET, &at(org, "/tokens"), None).await;
            call(
                Method::POST,
                &at(org, "/tokens"),
                Some(json!({"name": "More", "role": "viewer"})),
            )
            .await;
            call(Method::GET, "/api/v1/auth/session", None).await;
            call(Method::PATCH, "/api/v1/me", Some(json!({"name": "Bot"}))).await;
            call(Method::GET, "/api/v1/me/tokens", None).await;
            call(Method::GET, "/api/v1/users", None).await;
            call(Method::GET, "/api/v1/audit", None).await;
            call(Method::GET, "/api/v1/admin/blocked-hosts", None).await;
            let rows: Vec<(&str, StatusCode, StatusCode)> = FAMILIES
                .iter()
                .zip(seen.iter().zip(statuses))
                .map(|(family, (got, want))| (*family, *got, want))
                .collect();
            for (family, got, want) in rows {
                assert_eq!(got, want, "{which} {role} token: {family}");
            }
        }
    }
}

#[tokio::test]
async fn token_links_belong_to_the_token() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let mut team = Team::new(&world).await;
        let org = team.org;
        let links = format!("/api/v1/workspaces/{org}/links");
        let (id, secret) = token(&mut team.admin, org, "member").await;
        let made = with(
            &world,
            &secret,
            Method::POST,
            &links,
            Some(json!({"target_url": "https://e.com", "slug": "bot"})),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        let json = made.json();
        assert_eq!(json["created_by"], -id, "{which}");
        let link = json["id"].as_i64().unwrap();
        let path = format!("/api/v1/links/{link}");
        // A person who is a Member cannot change it; an Admin can.
        let refused = team
            .member
            .call(Method::PATCH, &path, Some(json!({"title": "Mine"})))
            .await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{which}");
        let changed = team
            .admin
            .call(Method::PATCH, &path, Some(json!({"title": "Admin"})))
            .await;
        assert_eq!(changed.status, StatusCode::OK, "{which}");
        // A Member token cannot change a person's link.
        let person = team
            .member
            .call(
                Method::POST,
                &links,
                Some(json!({"target_url": "https://e.com"})),
            )
            .await;
        let person = person.json()["id"].as_i64().unwrap();
        let refused = with(
            &world,
            &secret,
            Method::PATCH,
            &format!("/api/v1/links/{person}"),
            Some(json!({"title": "Bot"})),
        )
        .await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{which}");
        // The history and the activity name the token, never a person.
        let history = team
            .owner
            .call(Method::GET, &format!("{path}/history"), None)
            .await;
        assert_eq!(history.json()["items"][0]["changed_by"], -id, "{which}");
        let activity = team
            .owner
            .call(Method::GET, &at(org, "/activity?per_page=100"), None)
            .await;
        let created = activity.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["action"] == "link.created" && e["detail"] == "bot")
            .cloned()
            .unwrap();
        assert_eq!(created["token_name"], "member script", "{which}");
        assert_eq!(created["created_by"], -id, "{which}");
        assert_eq!(created["created_by_email"], Value::Null, "{which}");
        // The site admins' log names it too.
        let audit = team
            .site_admin
            .call(Method::GET, "/api/v1/audit", None)
            .await;
        let names: Vec<Value> = audit.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["token_name"].clone())
            .collect();
        assert!(names.contains(&json!("member script")), "{which}");
        // A tag the token names on a link is the token's too.
        let tagged = with(
            &world,
            &secret,
            Method::PATCH,
            &path,
            Some(json!({"tags": ["bots"]})),
        )
        .await;
        assert_eq!(tagged.status, StatusCode::OK, "{which}");
        let activity = team
            .owner
            .call(Method::GET, &at(org, "/activity?per_page=100"), None)
            .await;
        let tag_event = activity.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["action"] == "tag.created")
            .cloned()
            .unwrap();
        assert_eq!(tag_event["token_name"], "member script", "{which}");
    }
}

#[tokio::test]
async fn tokens_outlive_their_maker_not_their_organization() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut owner, _) = world.signed_in("owner@example.com", Role::Member).await;
        let org = create(&mut owner, "Acme").await;
        let (mut admin, admin_user) =
            join(&world, &mut owner, org, "admin@example.com", "admin").await;
        let (id, secret) = token(&mut admin, org, "member").await;
        let links = format!("/api/v1/workspaces/{org}/links");
        // Its maker leaves: it keeps working.
        let left = admin
            .call(
                Method::DELETE,
                &at(org, &format!("/members/{}", admin_user.id)),
                None,
            )
            .await;
        assert_eq!(left.status, StatusCode::NO_CONTENT, "{which}");
        let answer = with(&world, &secret, Method::GET, &links, None).await;
        assert_eq!(answer.status, StatusCode::OK, "{which}");
        // Its use is recorded, at most once a minute.
        let used = |answer: &Answer| answer.json()["items"][0]["last_used_at"].clone();
        let listed = owner.call(Method::GET, &at(org, "/tokens"), None).await;
        assert_eq!(used(&listed), START, "{which}");
        world.clock.advance(59);
        with(&world, &secret, Method::GET, &links, None).await;
        let listed = owner.call(Method::GET, &at(org, "/tokens"), None).await;
        assert_eq!(used(&listed), START, "{which}");
        world.clock.advance(1);
        with(&world, &secret, Method::GET, &links, None).await;
        let listed = owner.call(Method::GET, &at(org, "/tokens"), None).await;
        assert_eq!(used(&listed), START + 60, "{which}");
        // Deleting the organization stops it; restoring starts it again.
        let deleted = owner.call(Method::DELETE, &at(org, ""), None).await;
        assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{which}");
        let answer = with(&world, &secret, Method::GET, &links, None).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{which}");
        let restored = owner.call(Method::POST, &at(org, "/restore"), None).await;
        assert_eq!(restored.status, StatusCode::OK, "{which}");
        let answer = with(&world, &secret, Method::GET, &links, None).await;
        assert_eq!(answer.status, StatusCode::OK, "{which}");
        // Revoking is for good.
        let revoked = owner
            .call(Method::DELETE, &at(org, &format!("/tokens/{id}")), None)
            .await;
        assert_eq!(revoked.status, StatusCode::NO_CONTENT, "{which}");
        let answer = with(&world, &secret, Method::GET, &links, None).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{which}");
        // An unknown token of the same shape, too.
        let answer = with(&world, "hywarp-org_unknown", Method::GET, &links, None).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{which}");
    }
}

#[tokio::test]
async fn tokens_have_their_own_creation_limit() {
    let world = World::with_env(&[("LINK_CREATE_PER_HOUR", "2")]).await;
    let (mut owner, _) = world.signed_in("owner@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    let (_, secret) = token(&mut owner, org, "member").await;
    let links = format!("/api/v1/workspaces/{org}/links");
    let body = || Some(json!({"target_url": "https://e.com"}));
    for _ in 0..2 {
        let made = with(&world, &secret, Method::POST, &links, body()).await;
        assert_eq!(made.status, StatusCode::CREATED);
    }
    let limited = with(&world, &secret, Method::POST, &links, body()).await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    // The person who made it has their own.
    let made = owner.call(Method::POST, &links, body()).await;
    assert_eq!(made.status, StatusCode::CREATED);
}
