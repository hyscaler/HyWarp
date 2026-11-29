// SPDX-License-Identifier: AGPL-3.0-or-later

//! Organizations, members and invitations, each role against each action
//! on every engine.

use tokio::sync::mpsc::UnboundedReceiver;

use super::email::{next_mail, smtp_server, token_in};
use super::*;

/// Worlds on every engine that send email to a test server.
async fn mail_worlds() -> Vec<(World, UnboundedReceiver<String>)> {
    let mut worlds = Vec::new();
    for t in testkit::all().await {
        let (url, received) = smtp_server().await;
        let env = [
            ("SMTP_URL", url.as_str()),
            ("SMTP_FROM", "App <no-reply@example.com>"),
        ];
        worlds.push((
            World::build_on(t, &env, TotpPolicy::Optional).await,
            received,
        ));
    }
    worlds
}

/// A SQLite world that sends email to a test server.
async fn mail_world() -> (World, UnboundedReceiver<String>) {
    let (url, received) = smtp_server().await;
    let world = World::with_env(&[
        ("SMTP_URL", &url),
        ("SMTP_FROM", "App <no-reply@example.com>"),
    ])
    .await;
    (world, received)
}

/// Creates an organization and answers its ID.
async fn create(client: &mut Client, name: &str) -> i64 {
    let answer = client
        .call(
            Method::POST,
            "/api/v1/organizations",
            Some(json!({ "name": name })),
        )
        .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    answer.json()["id"].as_i64().unwrap()
}

async fn invite(client: &mut Client, org: i64, email: &str, role: &str) -> Answer {
    client
        .call(
            Method::POST,
            &format!("/api/v1/organizations/{org}/invitations"),
            Some(json!({"email": email, "role": role})),
        )
        .await
}

/// Invites `email` and answers the token the email carried.
async fn invite_token(
    client: &mut Client,
    received: &mut UnboundedReceiver<String>,
    org: i64,
    email: &str,
    role: &str,
) -> String {
    let answer = invite(client, org, email, role).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    let mail = next_mail(received).await;
    assert!(mail.contains(&format!("To: {email}")), "{mail}");
    token_in(&mail, "/invite")
}

async fn accept(client: &mut Client, token: &str) -> Answer {
    client
        .call(
            Method::POST,
            "/api/v1/invitations/accept",
            Some(json!({ "token": token })),
        )
        .await
}

async fn lookup(client: &mut Client, token: &str) -> Answer {
    client
        .call(
            Method::POST,
            "/api/v1/invitations/lookup",
            Some(json!({ "token": token })),
        )
        .await
}

/// A signed-in member of `org` in `role`, through an invitation.
async fn member(
    world: &World,
    received: &mut UnboundedReceiver<String>,
    owner: &mut Client,
    org: i64,
    email: &str,
    role: &str,
) -> (Client, hywarp_db::User) {
    let (mut client, user) = world.signed_in(email, Role::Member).await;
    let token = invite_token(owner, received, org, email, role).await;
    let answer = accept(&mut client, &token).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    (client, user)
}

/// The newest `n` audit actions, oldest first.
async fn audit(world: &World, n: i64) -> Vec<String> {
    let (events, _) = world.t.db.list_events(n, 0).await.unwrap();
    let mut actions: Vec<String> = events
        .into_iter()
        .map(|e| format!("{} {}", e.action, e.target.unwrap_or_default()))
        .collect();
    actions.reverse();
    actions
}

/// Who calls, in the role matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Caller {
    Owner,
    Admin,
    Member,
    Viewer,
    Outsider,
    SiteAdmin,
}

#[tokio::test]
async fn each_role_against_each_action() {
    use Caller::*;
    let ok = StatusCode::OK;
    let created = StatusCode::CREATED;
    let gone = StatusCode::NO_CONTENT;
    let no = StatusCode::FORBIDDEN;
    let hidden = StatusCode::NOT_FOUND;
    let last = StatusCode::CONFLICT;
    // Path (with {o} the organization, {v1} and {v2} members, {i} an
    // invitation, {me} the caller), method, body, then what owner, admin,
    // member, viewer, outsider and site admin get, in this order.
    type Row = (Method, &'static str, Option<Value>, [StatusCode; 6]);
    let rows: Vec<Row> = vec![
        (
            Method::GET,
            "/api/v1/organizations/{o}",
            None,
            [ok, ok, ok, ok, hidden, hidden],
        ),
        (
            Method::GET,
            "/api/v1/organizations/{o}/members",
            None,
            [ok, ok, ok, ok, hidden, hidden],
        ),
        (
            Method::GET,
            "/api/v1/organizations/{o}/history",
            None,
            [ok, ok, no, no, hidden, hidden],
        ),
        (
            Method::GET,
            "/api/v1/organizations/{o}/members/history",
            None,
            [ok, ok, no, no, hidden, hidden],
        ),
        (
            Method::GET,
            "/api/v1/organizations/{o}/invitations",
            None,
            [ok, ok, no, no, hidden, hidden],
        ),
        (
            Method::POST,
            "/api/v1/organizations/{o}/invitations",
            Some(json!({"email": "new@example.com", "role": "viewer"})),
            [created, created, no, no, hidden, hidden],
        ),
        (
            Method::PATCH,
            "/api/v1/organizations/{o}/members/{v1}",
            Some(json!({"role": "viewer"})),
            [ok, ok, no, no, hidden, hidden],
        ),
        (
            Method::DELETE,
            "/api/v1/organizations/{o}/members/{v2}",
            None,
            [gone, gone, no, no, hidden, hidden],
        ),
        (
            Method::DELETE,
            "/api/v1/organizations/{o}/invitations/{i}",
            None,
            [gone, gone, no, no, hidden, hidden],
        ),
        (
            Method::GET,
            "/api/v1/workspaces/{o}/links",
            None,
            [ok, ok, ok, ok, hidden, hidden],
        ),
        (
            Method::POST,
            "/api/v1/workspaces/{o}/links",
            Some(json!({"target_url": "https://example.com"})),
            [created, created, created, no, hidden, hidden],
        ),
        (
            Method::PATCH,
            "/api/v1/organizations/{o}",
            Some(json!({"name": "Renamed"})),
            [ok, no, no, no, hidden, hidden],
        ),
        (
            Method::DELETE,
            "/api/v1/organizations/{o}",
            None,
            [gone, no, no, no, hidden, hidden],
        ),
        (
            Method::POST,
            "/api/v1/organizations/{o}/restore",
            None,
            [ok, hidden, hidden, hidden, hidden, hidden],
        ),
        // Leaving: everyone but the last Owner.
        (
            Method::DELETE,
            "/api/v1/organizations/{o}/members/{me}",
            None,
            [last, gone, gone, gone, hidden, hidden],
        ),
    ];
    let callers = [Owner, Admin, Member, Viewer, Outsider, SiteAdmin];
    for (n, caller) in callers.into_iter().enumerate() {
        for (world, mut received) in mail_worlds().await {
            let which = world.engine();
            let (mut owner, owner_user) = world.signed_in("owner@example.com", Role::Member).await;
            let org = create(&mut owner, "Acme").await;
            let v1 = member(
                &world,
                &mut received,
                &mut owner,
                org,
                "v1@example.com",
                "member",
            )
            .await
            .1
            .id;
            let v2 = member(
                &world,
                &mut received,
                &mut owner,
                org,
                "v2@example.com",
                "member",
            )
            .await
            .1
            .id;
            let answer = invite(&mut owner, org, "pending@example.com", "viewer").await;
            let _ = next_mail(&mut received).await;
            let invitation = answer.json()["id"].as_i64().unwrap();
            let (mut client, me) = match caller {
                Owner => (owner, owner_user),
                Admin | Member | Viewer => {
                    let role = format!("{caller:?}").to_lowercase();
                    member(
                        &world,
                        &mut received,
                        &mut owner,
                        org,
                        "caller@example.com",
                        &role,
                    )
                    .await
                }
                Outsider => world.signed_in("caller@example.com", Role::Member).await,
                SiteAdmin => world.signed_in("caller@example.com", Role::Admin).await,
            };
            for (method, path, body, expected) in &rows {
                let path = path
                    .replace("{o}", &org.to_string())
                    .replace("{v1}", &v1.to_string())
                    .replace("{v2}", &v2.to_string())
                    .replace("{i}", &invitation.to_string())
                    .replace("{me}", &me.id.to_string());
                let answer = client.call(method.clone(), &path, body.clone()).await;
                let want = expected[n];
                assert_eq!(
                    answer.status,
                    want,
                    "{which} {caller:?}: {method} {path}: {:?}",
                    answer.json()
                );
                if want == StatusCode::CREATED && path.ends_with("/invitations") {
                    let _ = next_mail(&mut received).await;
                }
            }
        }
    }
}

#[tokio::test]
async fn organizations_are_made_renamed_deleted_and_restored() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
        let answer = ada
            .call(
                Method::POST,
                "/api/v1/organizations",
                Some(json!({"name": " Acme, Inc. "})),
            )
            .await;
        assert_eq!(answer.status, StatusCode::CREATED, "{which}");
        let json = answer.json();
        assert_eq!(json["name"], "Acme, Inc.");
        assert_eq!(json["slug"], "acme-inc");
        assert_eq!(json["kind"], "organization");
        assert_eq!(json["role"], "owner");
        let org = json["id"].as_i64().unwrap();
        let listed = ada.call(Method::GET, "/api/v1/workspaces", None).await;
        assert_eq!(listed.json()["items"][1]["id"], org, "{which}");
        let one = ada
            .call(Method::GET, &format!("/api/v1/organizations/{org}"), None)
            .await;
        assert_eq!(one.json(), json, "{which}");

        // Slugs: sent, made from the name, taken, invalid.
        let beta = ada
            .call(
                Method::POST,
                "/api/v1/organizations",
                Some(json!({"name": "Beta", "slug": " Beta-Team "})),
            )
            .await;
        assert_eq!(beta.json()["slug"], "beta-team", "{which}");
        let cases = [
            (
                json!({"name": "Other", "slug": "acme-inc"}),
                "slug",
                "This address is taken. Choose another.",
            ),
            (
                json!({"name": "Acme Inc"}),
                "name",
                "This address is taken. Choose another.",
            ),
            (
                json!({"name": "!!!"}),
                "name",
                "This name gives no usable address",
            ),
            (json!({"name": "Ok", "slug": "x"}), "slug", "Use 3 to 40"),
            (
                json!({"name": "Ok", "slug": "admin"}),
                "slug",
                "This slug is reserved",
            ),
            (json!({"name": " ", "slug": "fine"}), "name", "Use 1 to 100"),
            (json!({"name": ""}), "name", "Use 1 to 100"),
        ];
        for (body, field, message) in cases {
            let answer = ada
                .call(Method::POST, "/api/v1/organizations", Some(body.clone()))
                .await;
            let errors = &problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
            assert!(
                errors[field].as_str().unwrap().starts_with(message),
                "{which} {body}: {errors}"
            );
            assert_eq!(errors.as_object().unwrap().len(), 1, "{body}: {errors}");
        }

        let path = format!("/api/v1/organizations/{org}");
        let renamed = ada
            .call(
                Method::PATCH,
                &path,
                Some(json!({"name": "Acme", "slug": "acme"})),
            )
            .await;
        assert_eq!(renamed.status, StatusCode::OK, "{which}");
        assert_eq!(
            (
                renamed.json()["name"].clone(),
                renamed.json()["slug"].clone()
            ),
            (json!("Acme"), json!("acme"))
        );
        let kept = ada
            .call(Method::PATCH, &path, Some(json!({"slug": " "})))
            .await;
        assert_eq!(kept.json()["slug"], "acme", "{which}");
        let bad = ada
            .call(
                Method::PATCH,
                &path,
                Some(json!({"name": "", "slug": "-x"})),
            )
            .await;
        let errors = &problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
        assert!(
            errors["name"].is_string() && errors["slug"].is_string(),
            "{errors}"
        );
        let clash = ada
            .call(Method::PATCH, &path, Some(json!({"slug": "beta-team"})))
            .await;
        assert_eq!(
            problem(&clash, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["slug"],
            "This address is taken. Choose another."
        );

        // A personal workspace is no organization.
        let personal = listed.json()["items"][0]["id"].as_i64().unwrap();
        for (method, suffix) in [
            (Method::GET, ""),
            (Method::DELETE, ""),
            (Method::GET, "/members"),
            (Method::GET, "/invitations"),
        ] {
            let answer = ada
                .call(
                    method,
                    &format!("/api/v1/organizations/{personal}{suffix}"),
                    None,
                )
                .await;
            problem(&answer, StatusCode::NOT_FOUND);
        }

        // Deleting and restoring.
        let deleted = ada.call(Method::DELETE, &path, None).await;
        assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{which}");
        problem(
            &ada.call(Method::GET, &path, None).await,
            StatusCode::NOT_FOUND,
        );
        let list = ada
            .call(Method::GET, "/api/v1/organizations/deleted", None)
            .await;
        let items = list.json()["items"].clone();
        assert_eq!(items.as_array().unwrap().len(), 1, "{which}");
        assert_eq!(items[0]["id"], org);
        assert_eq!(items[0]["name"], "Acme");
        assert_eq!(items[0]["deleted_at"], START);
        assert_eq!(items[0]["deleted_by"], ada_user.id);
        // Its slug is free meanwhile.
        let squat = create(&mut ada, "Acme").await;
        let restore = format!("/api/v1/organizations/{org}/restore");
        let refused = ada.call(Method::POST, &restore, None).await;
        problem(&refused, StatusCode::CONFLICT);
        ada.call(
            Method::DELETE,
            &format!("/api/v1/organizations/{squat}"),
            None,
        )
        .await;
        let restored = ada.call(Method::POST, &restore, None).await;
        assert_eq!(restored.status, StatusCode::OK, "{which}");
        assert_eq!(restored.json()["slug"], "acme");
        problem(
            &ada.call(Method::POST, &restore, None).await,
            StatusCode::NOT_FOUND,
        );

        let history = ada
            .call(
                Method::GET,
                &format!("/api/v1/organizations/{org}/history"),
                None,
            )
            .await;
        let changes: Vec<Value> = history.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| json!([v["version"], v["change"], v["slug"], v["changed_by"]]))
            .collect();
        assert_eq!(
            changes,
            [
                json!([1, "created", "acme-inc", ada_user.id]),
                json!([2, "updated", "acme", ada_user.id]),
                json!([3, "updated", "acme", ada_user.id]),
                json!([4, "deleted", "acme", ada_user.id]),
                json!([5, "restored", "acme", ada_user.id]),
            ],
            "{which}"
        );
        let events = audit(&world, 50).await;
        for expected in [
            format!("organization.created organization:{org}"),
            format!("organization.updated organization:{org}"),
            format!("organization.deleted organization:{org}"),
            format!("organization.restored organization:{org}"),
        ] {
            assert!(
                events.contains(&expected),
                "{which}: {expected} in {events:?}"
            );
        }
    }
}

#[tokio::test]
async fn members_change_roles_leave_and_are_removed() {
    for (world, mut received) in mail_worlds().await {
        let which = world.engine();
        let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
        let org = create(&mut ada, "Acme").await;
        let (mut bob, bob_user) = member(
            &world,
            &mut received,
            &mut ada,
            org,
            "bob@example.com",
            "admin",
        )
        .await;
        let (mut cy, cy_user) = member(
            &world,
            &mut received,
            &mut ada,
            org,
            "cy@example.com",
            "viewer",
        )
        .await;
        let members = ada
            .call(
                Method::GET,
                &format!("/api/v1/organizations/{org}/members"),
                None,
            )
            .await;
        let rows: Vec<Value> = members.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| json!([m["email"], m["role"]]))
            .collect();
        assert_eq!(
            rows,
            [
                json!(["ada@example.com", "owner"]),
                json!(["bob@example.com", "admin"]),
                json!(["cy@example.com", "viewer"]),
            ],
            "{which}"
        );
        let role =
            |user: &hywarp_db::User| format!("/api/v1/organizations/{org}/members/{}", user.id);

        // An admin manages members below Owner, and no Owner.
        world.clock.advance(60);
        let promoted = bob
            .call(
                Method::PATCH,
                &role(&cy_user),
                Some(json!({"role": "admin"})),
            )
            .await;
        assert_eq!(promoted.status, StatusCode::OK, "{which}");
        assert_eq!(promoted.json()["role"], "admin");
        assert_eq!(promoted.json()["updated_by"], bob_user.id);
        assert_eq!(promoted.json()["updated_at"], START + 60);
        assert_eq!(promoted.json()["created_at"], START);
        for body in [json!({"role": "owner"})] {
            let answer = bob.call(Method::PATCH, &role(&cy_user), Some(body)).await;
            problem(&answer, StatusCode::FORBIDDEN);
        }
        let answer = bob
            .call(
                Method::PATCH,
                &role(&ada_user),
                Some(json!({"role": "member"})),
            )
            .await;
        problem(&answer, StatusCode::FORBIDDEN);
        problem(
            &bob.call(Method::DELETE, &role(&ada_user), None).await,
            StatusCode::FORBIDDEN,
        );
        let bad = bob
            .call(
                Method::PATCH,
                &role(&cy_user),
                Some(json!({"role": "root"})),
            )
            .await;
        assert_eq!(
            problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["role"],
            "Choose owner, admin, member or viewer."
        );
        let nobody = bob
            .call(
                Method::PATCH,
                &format!("/api/v1/organizations/{org}/members/999999"),
                Some(json!({"role": "viewer"})),
            )
            .await;
        problem(&nobody, StatusCode::NOT_FOUND);

        // The last Owner stays one.
        let alone = ada
            .call(
                Method::PATCH,
                &role(&ada_user),
                Some(json!({"role": "admin"})),
            )
            .await;
        problem(&alone, StatusCode::CONFLICT);
        problem(
            &ada.call(Method::DELETE, &role(&ada_user), None).await,
            StatusCode::CONFLICT,
        );
        // An Owner makes another, then steps down.
        let owner = ada
            .call(
                Method::PATCH,
                &role(&bob_user),
                Some(json!({"role": "owner"})),
            )
            .await;
        assert_eq!(owner.json()["role"], "owner", "{which}");
        let down = ada
            .call(
                Method::PATCH,
                &role(&ada_user),
                Some(json!({"role": "admin"})),
            )
            .await;
        assert_eq!(down.json()["role"], "admin", "{which}");
        // Now an admin, ada cannot remove the Owner.
        problem(
            &ada.call(Method::DELETE, &role(&bob_user), None).await,
            StatusCode::FORBIDDEN,
        );

        // Removal and leaving are soft; links stay.
        let link = cy
            .call(
                Method::POST,
                &format!("/api/v1/workspaces/{org}/links"),
                Some(json!({"target_url": "https://example.com", "slug": "kept"})),
            )
            .await;
        assert_eq!(link.status, StatusCode::CREATED, "{which}");
        let removed = bob.call(Method::DELETE, &role(&cy_user), None).await;
        assert_eq!(removed.status, StatusCode::NO_CONTENT, "{which}");
        problem(
            &cy.call(Method::GET, &format!("/api/v1/organizations/{org}"), None)
                .await,
            StatusCode::NOT_FOUND,
        );
        problem(
            &bob.call(Method::DELETE, &role(&cy_user), None).await,
            StatusCode::NOT_FOUND,
        );
        let links = bob
            .call(
                Method::GET,
                &format!("/api/v1/workspaces/{org}/links"),
                None,
            )
            .await;
        assert_eq!(links.json()["total"], 1, "{which}");
        let left = ada.call(Method::DELETE, &role(&ada_user), None).await;
        assert_eq!(left.status, StatusCode::NO_CONTENT, "{which}");
        assert_eq!(
            ada.call(Method::GET, "/api/v1/workspaces", None)
                .await
                .json()["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );

        let history = bob
            .call(
                Method::GET,
                &format!("/api/v1/organizations/{org}/members/history"),
                None,
            )
            .await;
        let rows: Vec<Value> = history.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| json!([v["user_id"], v["change"], v["role"]]))
            .collect();
        assert_eq!(
            rows,
            [
                json!([ada_user.id, "created", "owner"]),
                json!([bob_user.id, "created", "admin"]),
                json!([cy_user.id, "created", "viewer"]),
                json!([cy_user.id, "updated", "admin"]),
                json!([bob_user.id, "updated", "owner"]),
                json!([ada_user.id, "updated", "admin"]),
                json!([cy_user.id, "deleted", "admin"]),
                json!([ada_user.id, "deleted", "admin"]),
            ],
            "{which}"
        );
        let events = audit(&world, 50).await;
        for expected in [
            format!("member.joined organization:{org}:user:{}", bob_user.id),
            format!("member.role_changed organization:{org}:user:{}", cy_user.id),
            format!("member.removed organization:{org}:user:{}", cy_user.id),
            format!("member.left organization:{org}:user:{}", ada_user.id),
        ] {
            assert!(
                events.contains(&expected),
                "{which}: {expected} in {events:?}"
            );
        }
    }
}

#[tokio::test]
async fn invitations_are_sent_bound_and_used_once() {
    for (world, mut received) in mail_worlds().await {
        let which = world.engine();
        let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
        let org = create(&mut ada, "Acme").await;
        let (mut bob, bob_user) = world.signed_in("bob@example.com", Role::Member).await;
        let answer = invite(&mut ada, org, " Bob@Example.com ", "member").await;
        assert_eq!(answer.status, StatusCode::CREATED, "{which}");
        let json = answer.json();
        assert_eq!(json["email"], "bob@example.com");
        assert_eq!(json["role"], "member");
        assert_eq!(json["expires_at"], START + 7 * 86_400);
        assert_eq!(json["created_by"], ada_user.id);
        assert!(json.get("token").is_none(), "{json}");
        let mail = next_mail(&mut received).await;
        assert!(
            mail.contains("Subject: You are invited to an organization"),
            "{mail}"
        );
        assert!(mail.contains("Acme"), "{mail}");
        let token = token_in(&mail, "/invite");
        // The token is stored only as its hash.
        let db = &world.t.db;
        assert!(
            db.invitation_by_token(&token).await.unwrap().is_none(),
            "{which}"
        );
        let hash = hywarp_auth::token_hash(&token);
        assert!(
            db.invitation_by_token(&hash).await.unwrap().is_some(),
            "{which}"
        );

        let listed = ada
            .call(
                Method::GET,
                &format!("/api/v1/organizations/{org}/invitations"),
                None,
            )
            .await;
        assert_eq!(listed.json()["items"][0]["id"], json["id"], "{which}");
        // Twice is refused until revoked; members are refused.
        problem(
            &invite(&mut ada, org, "bob@example.com", "viewer").await,
            StatusCode::CONFLICT,
        );
        problem(
            &invite(&mut ada, org, "ada@example.com", "viewer").await,
            StatusCode::CONFLICT,
        );

        // Anyone with the link sees what it is for.
        let seen = lookup(&mut world.client(), &token).await;
        assert_eq!(
            seen.json(),
            json!({
                "organization": {"name": "Acme", "slug": "acme"},
                "email": "bob@example.com",
                "role": "member",
                "expires_at": START + 7 * 86_400,
                "registered": true,
            }),
            "{which}"
        );
        // Only the invited email accepts, signed in.
        problem(
            &accept(&mut world.client(), &token).await,
            StatusCode::UNAUTHORIZED,
        );
        let (mut eve, _) = world.signed_in("eve@example.com", Role::Member).await;
        problem(&accept(&mut eve, &token).await, StatusCode::FORBIDDEN);
        let joined = accept(&mut bob, &token).await;
        assert_eq!(joined.status, StatusCode::OK, "{which}");
        assert_eq!(
            (joined.json()["id"].clone(), joined.json()["role"].clone()),
            (json!(org), json!("member"))
        );
        // Used once.
        problem(&accept(&mut bob, &token).await, StatusCode::BAD_REQUEST);
        problem(
            &lookup(&mut world.client(), &token).await,
            StatusCode::BAD_REQUEST,
        );
        problem(
            &lookup(&mut world.client(), "nonsense").await,
            StatusCode::BAD_REQUEST,
        );
        assert!(audit(&world, 5).await.contains(&format!(
            "member.joined organization:{org}:user:{}",
            bob_user.id
        )));

        // Expired.
        let late = invite_token(&mut ada, &mut received, org, "cy@example.com", "viewer").await;
        // Ada's session slides on with her use; the invitation does not.
        world.clock.advance(3 * 86_400);
        ada.call(Method::GET, "/api/v1/workspaces", None).await;
        world.clock.advance(4 * 86_400);
        let (mut cy, _) = world.signed_in("cy@example.com", Role::Member).await;
        problem(&accept(&mut cy, &late).await, StatusCode::BAD_REQUEST);
        // Expired ones are listed, and do not block a new invitation.
        let pending = ada
            .call(
                Method::GET,
                &format!("/api/v1/organizations/{org}/invitations"),
                None,
            )
            .await;
        assert_eq!(
            pending.json()["items"].as_array().unwrap().len(),
            1,
            "{which}"
        );
        let fresh = invite_token(&mut ada, &mut received, org, "cy@example.com", "viewer").await;

        // Revoked.
        let id = ada
            .call(
                Method::GET,
                &format!("/api/v1/organizations/{org}/invitations"),
                None,
            )
            .await
            .json()["items"][0]["id"]
            .as_i64()
            .unwrap();
        let revoke = format!("/api/v1/organizations/{org}/invitations/{id}");
        assert_eq!(
            ada.call(Method::DELETE, &revoke, None).await.status,
            StatusCode::NO_CONTENT
        );
        problem(
            &ada.call(Method::DELETE, &revoke, None).await,
            StatusCode::NOT_FOUND,
        );
        problem(&accept(&mut cy, &fresh).await, StatusCode::BAD_REQUEST);
        assert!(
            audit(&world, 3)
                .await
                .contains(&format!("invitation.revoked invitation:{id}"))
        );
    }
}

#[tokio::test]
async fn invitations_are_checked_and_limited() {
    // Without SMTP there is no way to send the link.
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut ada, "Acme").await;
    problem(
        &invite(&mut ada, org, "bob@example.com", "viewer").await,
        StatusCode::CONFLICT,
    );

    let (world, mut received) = mail_world().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut ada, "Acme").await;
    let other = create(&mut ada, "Other").await;
    let bad = invite(&mut ada, org, "nope", "root").await;
    let errors = &problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    assert_eq!(errors["email"], "Enter a valid email address.");
    assert_eq!(errors["role"], "Choose owner, admin, member or viewer.");
    let bad_role = invite(&mut ada, org, "ok@example.com", "root").await;
    let errors = &problem(&bad_role, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    assert_eq!(errors.as_object().unwrap().len(), 1, "{errors}");

    // Admins invite up to their own role, and revoke the same.
    let (mut bob, _) = member(
        &world,
        &mut received,
        &mut ada,
        org,
        "bob@example.com",
        "admin",
    )
    .await;
    problem(
        &invite(&mut bob, org, "x@example.com", "owner").await,
        StatusCode::FORBIDDEN,
    );
    let admin = invite(&mut bob, org, "x@example.com", "admin").await;
    assert_eq!(admin.status, StatusCode::CREATED);
    let _ = next_mail(&mut received).await;
    let owner = invite(&mut ada, org, "y@example.com", "owner").await;
    let _ = next_mail(&mut received).await;
    let owner_id = owner.json()["id"].as_i64().unwrap();
    let revoke = format!("/api/v1/organizations/{org}/invitations/{owner_id}");
    problem(
        &bob.call(Method::DELETE, &revoke, None).await,
        StatusCode::FORBIDDEN,
    );
    // An invitation to their own role, an admin revokes; an Owner revokes
    // one to Owner.
    let admin_id = admin.json()["id"].as_i64().unwrap();
    let own = format!("/api/v1/organizations/{org}/invitations/{admin_id}");
    assert_eq!(
        bob.call(Method::DELETE, &own, None).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        ada.call(Method::DELETE, &revoke, None).await.status,
        StatusCode::NO_CONTENT
    );
    // An invitation of another organization is not found here.
    let elsewhere = invite(&mut ada, other, "z@example.com", "viewer").await;
    let _ = next_mail(&mut received).await;
    let elsewhere = elsewhere.json()["id"].as_i64().unwrap();
    problem(
        &ada.call(
            Method::DELETE,
            &format!("/api/v1/organizations/{org}/invitations/{elsewhere}"),
            None,
        )
        .await,
        StatusCode::NOT_FOUND,
    );
    // Without randomness, no token.
    world.clock.break_randomness();
    problem(
        &invite(&mut ada, org, "r@example.com", "viewer").await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );

    // Each inviter sends a limited number per window.
    let (world, _received) = mail_world().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut ada, "Acme").await;
    for n in 0..20 {
        let answer = invite(&mut ada, org, &format!("u{n}@example.com"), "viewer").await;
        assert_eq!(answer.status, StatusCode::CREATED, "{n}");
    }
    let limited = invite(&mut ada, org, "u20@example.com", "viewer").await;
    problem(&limited, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn accepted_invitations_are_not_revoked() {
    let (world, mut received) = mail_world().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut ada, "Acme").await;
    let answer = invite(&mut ada, org, "bob@example.com", "viewer").await;
    let id = answer.json()["id"].as_i64().unwrap();
    let token = token_in(&next_mail(&mut received).await, "/invite");
    let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
    assert_eq!(accept(&mut bob, &token).await.status, StatusCode::OK);
    problem(
        &ada.call(
            Method::DELETE,
            &format!("/api/v1/organizations/{org}/invitations/{id}"),
            None,
        )
        .await,
        StatusCode::NOT_FOUND,
    );
}

#[tokio::test]
async fn an_unconfirmed_email_does_not_accept() {
    let (world, mut received) = mail_world().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut ada, "Acme").await;
    let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
    let token = invite_token(&mut ada, &mut received, org, "bob@example.com", "viewer").await;
    world
        .t
        .db
        .execute_raw_for_tests("UPDATE users SET email_verified_at = NULL")
        .await;
    problem(&accept(&mut bob, &token).await, StatusCode::FORBIDDEN);
}

/// Signs up from an address of its own, past the limit per address.
async fn sign_up(world: &World, body: Value) -> Answer {
    static ADDRESSES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let mut client = world.client();
    let n = ADDRESSES.fetch_add(1, Ordering::SeqCst);
    client.ip = format!("10.9.{}.{}", n / 250, n % 250 + 1).leak();
    client
        .call(Method::POST, "/api/v1/auth/sign-up", Some(body))
        .await
}

#[tokio::test]
async fn sign_ups_make_organizations() {
    let world = World::new().await;
    let made = sign_up(
        &world,
        json!({
            "name": "Bob", "email": "bob@example.com", "password": PASSWORD,
            "organization_name": "Bob Co",
        }),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    let bob = made.json()["user"]["id"].as_i64().unwrap();
    let workspaces = world.t.db.workspaces(bob).await.unwrap();
    assert_eq!(workspaces.len(), 2);
    let org = &workspaces[1];
    assert_eq!(
        (org.slug.as_deref(), org.role),
        (Some("bob-co"), hywarp_db::WorkspaceRole::Owner)
    );
    assert!(
        audit(&world, 5)
            .await
            .contains(&format!("organization.created organization:{}", org.id))
    );
    // An empty organization name makes none.
    let plain = sign_up(
        &world,
        json!({
            "name": "Cy", "email": "cy@example.com", "password": PASSWORD,
            "organization_name": " ",
        }),
    )
    .await;
    let cy = plain.json()["user"]["id"].as_i64().unwrap();
    assert_eq!(world.t.db.workspaces(cy).await.unwrap().len(), 1);

    // A taken slug is refused, never joined.
    let cases = [
        (json!({"organization_name": "Bob Co"}), "organization_name"),
        (
            json!({"organization_name": "X", "organization_slug": "bob-co"}),
            "organization_slug",
        ),
    ];
    for (n, (extra, field)) in cases.into_iter().enumerate() {
        let email = format!("d{n}@example.com");
        let mut body = json!({"name": "D", "email": email, "password": PASSWORD});
        for (key, value) in extra.as_object().unwrap() {
            body[key] = value.clone();
        }
        let answer = sign_up(&world, body).await;
        let errors = &problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
        assert_eq!(
            errors[field], "This address is taken. Choose another.",
            "{errors}"
        );
        assert!(
            world
                .t
                .db
                .credentials_by_email(&email)
                .await
                .unwrap()
                .is_none()
        );
    }
    // Every field is checked at once.
    let bad = sign_up(
        &world,
        json!({
            "name": "", "email": "nope", "password": PASSWORD,
            "organization_name": "!!",
        }),
    )
    .await;
    let errors = &problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    for field in ["name", "email", "organization_name"] {
        assert!(errors[field].is_string(), "{field}: {errors}");
    }
    let only_org = sign_up(
        &world,
        json!({
            "name": "E", "email": "e@example.com", "password": PASSWORD,
            "organization_name": "Fine", "organization_slug": "-",
        }),
    )
    .await;
    let errors = &problem(&only_org, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    assert_eq!(errors.as_object().unwrap().len(), 1, "{errors}");
    // A taken email with a free slug is the usual conflict.
    let taken = sign_up(
        &world,
        json!({
            "name": "B", "email": "bob@example.com", "password": PASSWORD,
            "organization_name": "Fresh Co",
        }),
    )
    .await;
    problem(&taken, StatusCode::CONFLICT);
    assert!(
        !world
            .t
            .db
            .organization_slug_taken("fresh-co")
            .await
            .unwrap()
    );
    // Both taken: the slug is checked first.
    let both = sign_up(
        &world,
        json!({
            "name": "B", "email": "bob@example.com", "password": PASSWORD,
            "organization_name": "Bob Co",
        }),
    )
    .await;
    assert_eq!(
        problem(&both, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["organization_name"],
        "This address is taken. Choose another."
    );
}

fn invited_sign_up(email: &str, token: &str) -> Value {
    json!({"name": "Bob", "email": email, "password": PASSWORD, "invitation": token})
}

#[tokio::test]
async fn sign_ups_accept_invitations() {
    for (world, mut received) in mail_worlds().await {
        let which = world.engine();
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let org = create(&mut ada, "Acme").await;
        let token = invite_token(&mut ada, &mut received, org, "bob@example.com", "member").await;
        let seen = lookup(&mut world.client(), &token).await;
        assert_eq!(seen.json()["registered"], false, "{which}");
        let wrong = sign_up(&world, invited_sign_up("eve@example.com", &token)).await;
        assert_eq!(
            problem(&wrong, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["email"],
            "Use the email address the invitation was sent to."
        );
        let unknown = sign_up(&world, invited_sign_up("bob@example.com", "nope")).await;
        problem(&unknown, StatusCode::BAD_REQUEST);
        // With SMTP too, the link confirmed the email: signed in at once.
        let mut client = world.client();
        let joined = client
            .call(
                Method::POST,
                "/api/v1/auth/sign-up",
                Some(invited_sign_up(" BOB@example.com", &token)),
            )
            .await;
        assert_eq!(
            joined.status,
            StatusCode::CREATED,
            "{which}: {:?}",
            joined.json()
        );
        let bob = joined.json()["user"]["id"].as_i64().unwrap();
        assert!(
            joined.json()["user"]["email_verified_at"].is_number(),
            "{which}"
        );
        let mine = client
            .call(Method::GET, &format!("/api/v1/organizations/{org}"), None)
            .await;
        assert_eq!(mine.json()["role"], "member", "{which}");
        assert!(
            audit(&world, 5)
                .await
                .contains(&format!("member.joined organization:{org}:user:{bob}")),
            "{which}"
        );
        // An invited email that has an account signs in instead.
        world.user("cy@example.com", Role::Member).await;
        let token = invite_token(&mut ada, &mut received, org, "cy@example.com", "viewer").await;
        let exists = sign_up(&world, invited_sign_up("cy@example.com", &token)).await;
        problem(&exists, StatusCode::CONFLICT);
    }
}

#[tokio::test]
async fn sign_ups_with_email_make_organizations() {
    let (world, mut received) = mail_world().await;
    let body = json!({
        "name": "Bob", "email": "bob@example.com", "password": PASSWORD,
        "organization_name": "Bob Co",
    });
    let answer = sign_up(&world, body).await;
    assert_eq!(answer.status, StatusCode::ACCEPTED);
    let _ = next_mail(&mut received).await;
    let bob = world
        .t
        .db
        .credentials_by_email("bob@example.com")
        .await
        .unwrap()
        .unwrap()
        .user;
    assert_eq!(world.t.db.workspaces(bob.id).await.unwrap().len(), 2);
    assert!(
        audit(&world, 5)
            .await
            .iter()
            .any(|e| e.starts_with("organization.created"))
    );
    // The email again with a free slug: a note, as always.
    let again = json!({
        "name": "Bob", "email": "bob@example.com", "password": PASSWORD,
        "organization_name": "Other Co",
    });
    let answer = sign_up(&world, again).await;
    assert_eq!(answer.status, StatusCode::ACCEPTED);
    let note = next_mail(&mut received).await;
    assert!(note.contains("You already have an account"), "{note}");
}

/// A trigger that makes a write fail.
fn fail(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
}

/// A trigger that skips a write, as if another request changed the row
/// first.
fn skip(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(IGNORE); END").leak()
}

/// A trigger that takes a slug just before an organization is inserted
/// with it, as a request in between would.
const RACE_FOR_SLUG: &str = "CREATE TRIGGER f BEFORE INSERT ON workspaces \
     WHEN NEW.kind = 'organization' BEGIN \
     INSERT INTO workspaces (kind, name, slug, created_at, updated_at) \
     VALUES ('organization', 'First', NEW.slug, 1, 1); END";

#[tokio::test]
async fn races_answer_as_if_in_order() {
    // A slug taken between the check and the write.
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    world.t.db.execute_raw_for_tests(RACE_FOR_SLUG).await;
    let answer = ada
        .call(
            Method::POST,
            "/api/v1/organizations",
            Some(json!({"name": "Acme"})),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["name"],
        "This address is taken. Choose another."
    );
    let body = json!({
        "name": "Bob", "email": "bob@example.com", "password": PASSWORD,
        "organization_name": "Bob Co", "organization_slug": "bob-co",
    });
    let answer = sign_up(&world, body.clone()).await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["organization_slug"],
        "This address is taken. Choose another."
    );
    let (world, _received) = mail_world().await;
    world.t.db.execute_raw_for_tests(RACE_FOR_SLUG).await;
    problem(
        &sign_up(&world, body).await,
        StatusCode::UNPROCESSABLE_ENTITY,
    );

    // Rows changed by someone else first.
    let cases: [(&'static str, Method, &str, StatusCode); 6] = [
        (
            skip("BEFORE UPDATE ON workspaces"),
            Method::PATCH,
            "/api/v1/organizations/{o}",
            StatusCode::NOT_FOUND,
        ),
        (
            skip("BEFORE UPDATE ON workspaces"),
            Method::DELETE,
            "/api/v1/organizations/{o}",
            StatusCode::NOT_FOUND,
        ),
        (
            skip("BEFORE UPDATE ON workspaces"),
            Method::POST,
            "/api/v1/organizations/{g}/restore",
            StatusCode::NOT_FOUND,
        ),
        (
            skip("BEFORE UPDATE ON invitations"),
            Method::DELETE,
            "/api/v1/organizations/{o}/invitations/{i}",
            StatusCode::NOT_FOUND,
        ),
        (
            skip("BEFORE UPDATE ON invitations"),
            Method::POST,
            "/api/v1/invitations/accept",
            StatusCode::BAD_REQUEST,
        ),
        (
            "CREATE TRIGGER f AFTER UPDATE OF accepted_at ON invitations BEGIN \
             INSERT INTO workspace_members (workspace_id, user_id, role, created_at, updated_at) \
             VALUES (NEW.workspace_id, NEW.accepted_by, 'viewer', 1, 1); END",
            Method::POST,
            "/api/v1/invitations/accept",
            StatusCode::CONFLICT,
        ),
    ];
    for (trigger, method, path, status) in cases {
        let mut setup = Setup::new().await;
        setup.world.t.db.execute_raw_for_tests(trigger).await;
        let answer = setup.call(method.clone(), path).await;
        assert_eq!(
            answer.status,
            status,
            "{trigger}: {method} {path}: {:?}",
            answer.json()
        );
    }
}

/// An organization `o` owned by ada with bob as a member, a deleted one
/// `g`, an invitation `i` to carol (who has an account), and one to ada
/// for bob's organization.
struct Setup {
    world: World,
    ada: Client,
    org: i64,
    gone: i64,
    invitation: i64,
    carol_token: String,
    ada_token: String,
}

impl Setup {
    async fn new() -> Setup {
        let (world, mut received) = mail_world().await;
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let org = create(&mut ada, "Acme").await;
        let gone = create(&mut ada, "Gone").await;
        ada.call(
            Method::DELETE,
            &format!("/api/v1/organizations/{gone}"),
            None,
        )
        .await;
        let (mut bob, _) = member(
            &world,
            &mut received,
            &mut ada,
            org,
            "bob@example.com",
            "member",
        )
        .await;
        world.user("carol@example.com", Role::Member).await;
        world.user("dan@example.com", Role::Member).await;
        let carol_token =
            invite_token(&mut ada, &mut received, org, "carol@example.com", "viewer").await;
        let invitation = world.t.db.invitations(org).await.unwrap()[0].id;
        let beta = create(&mut bob, "Beta").await;
        let ada_token =
            invite_token(&mut bob, &mut received, beta, "ada@example.com", "viewer").await;
        Setup {
            world,
            ada,
            org,
            gone,
            invitation,
            carol_token,
            ada_token,
        }
    }

    /// Ada calls `path`, with a body fitting the route.
    async fn call(&mut self, method: Method, path: &str) -> Answer {
        let path = path
            .replace("{o}", &self.org.to_string())
            .replace("{g}", &self.gone.to_string())
            .replace("{i}", &self.invitation.to_string());
        let body = if path.ends_with("/invitations/accept") {
            Some(json!({ "token": self.ada_token }))
        } else if path.ends_with("/invitations/lookup") {
            Some(json!({ "token": self.carol_token }))
        } else if path.ends_with("/invitations") && method == Method::POST {
            Some(json!({"email": "dan@example.com", "role": "viewer"}))
        } else if path.contains("/members/") && method == Method::PATCH {
            Some(json!({"role": "viewer"}))
        } else if method == Method::PATCH {
            Some(json!({"name": "Renamed"}))
        } else if path == "/api/v1/organizations" {
            Some(json!({"name": "Fresh"}))
        } else {
            None
        };
        self.ada.call(method, &path, body).await
    }
}

/// A fault in the middle of a request answers `500`.
#[tokio::test]
async fn faults() {
    const DROP_MEMBERS: &str = "DROP TABLE workspace_members";
    const DROP_INVITATIONS: &str = "DROP TABLE invitations";
    const POISON_MEMBERS: &str = "UPDATE workspace_members SET created_at = 'poison'";
    const POISON_DAN: &str =
        "UPDATE users SET totp_last_step = 'poison' WHERE email = 'dan@example.com'";
    const POISON_CAROL: &str =
        "UPDATE users SET totp_last_step = 'poison' WHERE email = 'carol@example.com'";
    let bob_member = "/api/v1/organizations/{o}/members/{bob}";
    let cases: Vec<(&'static str, Method, &str)> = vec![
        (DROP_MEMBERS, Method::GET, "/api/v1/organizations/{o}"),
        (DROP_MEMBERS, Method::GET, "/api/v1/organizations/deleted"),
        (
            DROP_MEMBERS,
            Method::POST,
            "/api/v1/organizations/{g}/restore",
        ),
        (DROP_MEMBERS, Method::POST, "/api/v1/invitations/accept"),
        (
            fail("BEFORE INSERT ON workspaces"),
            Method::POST,
            "/api/v1/organizations",
        ),
        (
            "DROP TABLE workspaces_history",
            Method::GET,
            "/api/v1/organizations/{o}/history",
        ),
        (
            POISON_MEMBERS,
            Method::GET,
            "/api/v1/organizations/{o}/members",
        ),
        (POISON_MEMBERS, Method::PATCH, bob_member),
        (POISON_MEMBERS, Method::DELETE, bob_member),
        (
            "DROP TABLE workspaces",
            Method::POST,
            "/api/v1/organizations",
        ),
        (
            "DROP TABLE workspace_members_history",
            Method::GET,
            "/api/v1/organizations/{o}/members/history",
        ),
        (
            fail("BEFORE UPDATE ON workspaces"),
            Method::PATCH,
            "/api/v1/organizations/{o}",
        ),
        (
            fail("BEFORE UPDATE ON workspaces"),
            Method::DELETE,
            "/api/v1/organizations/{o}",
        ),
        (
            fail("BEFORE UPDATE ON workspaces"),
            Method::POST,
            "/api/v1/organizations/{g}/restore",
        ),
        (
            fail("BEFORE UPDATE ON workspace_members"),
            Method::PATCH,
            bob_member,
        ),
        (
            fail("BEFORE UPDATE ON workspace_members"),
            Method::DELETE,
            bob_member,
        ),
        (
            DROP_INVITATIONS,
            Method::GET,
            "/api/v1/organizations/{o}/invitations",
        ),
        (
            DROP_INVITATIONS,
            Method::DELETE,
            "/api/v1/organizations/{o}/invitations/{i}",
        ),
        (DROP_INVITATIONS, Method::POST, "/api/v1/invitations/lookup"),
        (
            DROP_INVITATIONS,
            Method::POST,
            "/api/v1/organizations/{o}/invitations",
        ),
        (
            fail("BEFORE INSERT ON invitations"),
            Method::POST,
            "/api/v1/organizations/{o}/invitations",
        ),
        (
            fail("BEFORE UPDATE ON invitations"),
            Method::DELETE,
            "/api/v1/organizations/{o}/invitations/{i}",
        ),
        (
            fail("BEFORE UPDATE ON invitations"),
            Method::POST,
            "/api/v1/invitations/accept",
        ),
        (
            POISON_DAN,
            Method::POST,
            "/api/v1/organizations/{o}/invitations",
        ),
        (POISON_CAROL, Method::POST, "/api/v1/invitations/lookup"),
    ];
    for (fault, method, path) in cases {
        let mut setup = Setup::new().await;
        let bob = setup
            .world
            .t
            .db
            .credentials_by_email("bob@example.com")
            .await
            .unwrap()
            .unwrap()
            .user
            .id;
        setup.world.t.db.execute_raw_for_tests(fault).await;
        let path = path.replace("{bob}", &bob.to_string());
        let answer = setup.call(method.clone(), &path).await;
        assert_eq!(
            answer.status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{fault}: {method} {path}: {:?}",
            answer.json()
        );
    }
    // A member's membership unreadable, when inviting them.
    let mut setup = Setup::new().await;
    setup.world.t.db.execute_raw_for_tests(POISON_MEMBERS).await;
    let org = setup.org;
    let answer = invite(&mut setup.ada, org, "bob@example.com", "viewer").await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

/// What a sign-up joined cannot be read back: the sign-up fails.
#[tokio::test]
async fn sign_ups_failing_after_joining() {
    let body = json!({
        "name": "Bob", "email": "bob@example.com", "password": PASSWORD,
        "organization_name": "Bob Co",
    });
    let world = World::new().await;
    world
        .t
        .db
        .execute_raw_for_tests(
            "CREATE TRIGGER f AFTER INSERT ON sessions BEGIN \
             UPDATE workspaces SET created_at = 'poison'; END",
        )
        .await;
    problem(
        &sign_up(&world, body.clone()).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
    let (world, _received) = mail_world().await;
    world
        .t
        .db
        .execute_raw_for_tests(
            "CREATE TRIGGER f AFTER INSERT ON email_tokens BEGIN \
             UPDATE workspaces SET created_at = 'poison'; END",
        )
        .await;
    problem(
        &sign_up(&world, body).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
}

#[tokio::test]
async fn no_invitations_before_setup() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::setup(
        dir.path().into(),
        HashMap::new(),
        "secret".into(),
        Runtime::system(),
    );
    let answer = Client::new(router(app))
        .call(
            Method::POST,
            "/api/v1/invitations/lookup",
            Some(json!({"token": "x"})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn members_do_not_join_twice() {
    let (world, mut received) = mail_world().await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut ada, "Acme").await;
    let (mut bob, bob_user) = world.signed_in("bob@example.com", Role::Member).await;
    let token = invite_token(&mut ada, &mut received, org, "bob@example.com", "viewer").await;
    // Bob joins another way meanwhile.
    let db = &world.t.db;
    let other = db
        .create_invitation(&hywarp_db::NewInvitation {
            workspace_id: org,
            email: "bob@example.com",
            role: hywarp_db::WorkspaceRole::Member,
            token_hash: "other",
            expires_at: START + 60,
            change: hywarp_db::Change {
                at: START,
                by: Some(ada_user.id),
            },
        })
        .await
        .unwrap();
    let change = hywarp_db::Change {
        at: START,
        by: Some(bob_user.id),
    };
    assert!(
        db.accept_invitation(&other, bob_user.id, &change)
            .await
            .unwrap()
    );
    problem(&accept(&mut bob, &token).await, StatusCode::CONFLICT);
}
