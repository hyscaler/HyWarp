// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the organization settings page calls: pages of members,
//! invitations sent again, the organization's own activity, its
//! description and logo, and the transfer of ownership
//! (docs/adr/0023-organization-switcher-and-settings.md).

use std::time::Duration;

use super::email::{next_mail, token_in};
use super::organizations::{
    accept, create, fail, invite, invite_token, lookup, mail_world, mail_worlds, member, skip,
};
use super::*;
use hywarp_links::logo::LOGO_MAX;

/// A one-pixel PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x62, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0\xff\xd9";
const WEBP: &[u8] =
    b"RIFF\x1a\0\0\0WEBPVP8L\x0d\0\0\0\x2f\0\0\0\x10\x07\x10\x11\x11\x88\x88\xfe\x07\0";
const SVG: &[u8] =
    b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(document.cookie)</script></svg>";
const HTML: &[u8] = b"<!doctype html><html><script>alert(1)</script></html>";

fn at(org: i64, rest: &str) -> String {
    format!("/api/v1/organizations/{org}{rest}")
}

async fn put_logo(client: &mut Client, org: i64, content_type: &str, bytes: &[u8]) -> Answer {
    let body = Some((content_type, bytes.to_vec()));
    client.send(Method::PUT, &at(org, "/logo"), body, &[]).await
}

fn id_of(answer: &Answer) -> i64 {
    answer.json()["id"]
        .as_i64()
        .unwrap_or_else(|| panic!("{:?}", answer.json()))
}

/// The invitation's send status once its email was sent or given up on.
async fn settled(world: &World, invitation: i64) -> String {
    for _ in 0..500 {
        let found = world.t.db.invitation(invitation).await.unwrap().unwrap();
        let status = found.send_status.unwrap();
        if status != "pending" {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the invitation's email was never sent or given up on");
}

/// The activity of `org` as `client` reads it, oldest first: who, what
/// and the detail.
async fn activity(client: &mut Client, org: i64) -> Vec<(String, String, String)> {
    let answer = client
        .call(Method::GET, &at(org, "/activity?per_page=100"), None)
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    let text = |value: &Value| value.as_str().unwrap_or("-").to_string();
    let mut events: Vec<(String, String, String)> = answer.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                text(&e["created_by_email"]),
                text(&e["action"]),
                text(&e["detail"]),
            )
        })
        .collect();
    events.reverse();
    events
}

/// Lets `days` pass one at a time, with a call from each client in
/// between so their sessions stay alive.
async fn pass_days(world: &World, clients: &mut [&mut Client], days: i64) {
    for _ in 0..days {
        world.clock.advance(86_400);
        for client in clients.iter_mut() {
            let answer = client.call(Method::GET, "/api/v1/auth/session", None).await;
            assert_eq!(answer.status, StatusCode::OK);
        }
    }
}

fn event(by: &str, action: &str, detail: &str) -> (String, String, String) {
    (by.into(), action.into(), detail.into())
}

#[tokio::test]
async fn each_role_against_each_settings_action() {
    let ok = StatusCode::OK;
    let gone = StatusCode::NO_CONTENT;
    let no = StatusCode::FORBIDDEN;
    let hidden = StatusCode::NOT_FOUND;
    let callers = [
        "owner",
        "admin",
        "member",
        "viewer",
        "outsider",
        "site admin",
    ];
    for (n, caller) in callers.into_iter().enumerate() {
        for (world, mut received) in mail_worlds().await {
            let which = world.engine();
            let (mut owner, _) = world.signed_in("owner@example.com", Role::Member).await;
            let org = create(&mut owner, "Acme").await;
            let heir = member(
                &world,
                &mut received,
                &mut owner,
                org,
                "heir@example.com",
                "member",
            )
            .await
            .1
            .id;
            let logo = put_logo(&mut owner, org, "image/png", PNG).await;
            assert_eq!(logo.status, ok, "{which}: {:?}", logo.json());
            let pending = id_of(&invite(&mut owner, org, "pending@example.com", "viewer").await);
            let boss = id_of(&invite(&mut owner, org, "boss@example.com", "owner").await);
            for _ in 0..2 {
                next_mail(&mut received).await;
            }
            let mut client = match caller {
                "owner" => owner,
                "admin" | "member" | "viewer" => {
                    let email = "caller@example.com";
                    member(&world, &mut received, &mut owner, org, email, caller)
                        .await
                        .0
                }
                "outsider" => world.signed_in("caller@example.com", Role::Member).await.0,
                _ => world.signed_in("caller@example.com", Role::Admin).await.0,
            };
            // What owner, admin, member, viewer, outsider and site admin
            // get, in this order.
            type Row = (Method, String, Option<Value>, [StatusCode; 6]);
            let rows: Vec<Row> = vec![
                (
                    Method::GET,
                    at(org, "/members?q=heir&per_page=1"),
                    None,
                    [ok, ok, ok, ok, hidden, hidden],
                ),
                (
                    Method::GET,
                    at(org, "/activity"),
                    None,
                    [ok, ok, no, no, hidden, hidden],
                ),
                (
                    Method::PATCH,
                    at(org, ""),
                    Some(json!({"description": "Rockets"})),
                    [ok, ok, no, no, hidden, hidden],
                ),
                (
                    Method::PATCH,
                    at(org, ""),
                    Some(json!({"slug": "acme-rockets"})),
                    [ok, no, no, no, hidden, hidden],
                ),
                (
                    Method::PUT,
                    at(org, "/logo"),
                    None,
                    [ok, ok, no, no, hidden, hidden],
                ),
                (
                    Method::GET,
                    at(org, "/logo"),
                    None,
                    [ok, ok, ok, ok, hidden, hidden],
                ),
                (
                    Method::DELETE,
                    at(org, "/logo"),
                    None,
                    [gone, gone, no, no, hidden, hidden],
                ),
                (
                    Method::GET,
                    at(org, "/invitations?per_page=1"),
                    None,
                    [ok, ok, no, no, hidden, hidden],
                ),
                (
                    Method::POST,
                    at(org, &format!("/invitations/{pending}/resend")),
                    None,
                    [ok, ok, no, no, hidden, hidden],
                ),
                (
                    Method::POST,
                    at(org, &format!("/invitations/{boss}/resend")),
                    None,
                    [ok, no, no, no, hidden, hidden],
                ),
                (
                    Method::POST,
                    at(org, "/transfer"),
                    Some(json!({ "user_id": heir })),
                    [ok, no, no, no, hidden, hidden],
                ),
            ];
            for (method, path, body, expected) in rows {
                let answer = if method == Method::PUT {
                    put_logo(&mut client, org, "image/png", PNG).await
                } else {
                    client.call(method.clone(), &path, body).await
                };
                assert_eq!(
                    answer.status,
                    expected[n],
                    "{which} {caller}: {method} {path}: {:?}",
                    answer.json()
                );
            }
        }
    }
}

#[tokio::test]
async fn members_are_listed_in_pages() {
    for (world, mut received) in mail_worlds().await {
        let which = world.engine();
        let (mut owner, ada) = world.signed_in("ada@example.com", Role::Member).await;
        let org = create(&mut owner, "Acme").await;
        let (mut viewer, bob) = member(
            &world,
            &mut received,
            &mut owner,
            org,
            "bob@example.com",
            "viewer",
        )
        .await;
        member(
            &world,
            &mut received,
            &mut owner,
            org,
            "cy@other.test",
            "admin",
        )
        .await;
        let all = viewer.call(Method::GET, &at(org, "/members"), None).await;
        let json = all.json();
        assert_eq!(
            (&json["total"], &json["page"], &json["per_page"]),
            (&json!(3), &json!(1), &json!(20)),
            "{which}"
        );
        let emails = |json: &Value| -> Vec<String> {
            json["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| m["email"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(
            emails(&json),
            ["ada@example.com", "cy@other.test", "bob@example.com"],
            "{which}"
        );
        assert_eq!(
            json["items"][0],
            json!({
                "user_id": ada.id, "email": "ada@example.com", "name": "Test User",
                "role": "owner", "created_at": START, "updated_at": START,
                "created_by": ada.id, "updated_by": ada.id,
            }),
            "{which}"
        );
        let second = owner
            .call(Method::GET, &at(org, "/members?page=2&per_page=2"), None)
            .await
            .json();
        assert_eq!(emails(&second), ["bob@example.com"], "{which}");
        assert_eq!(
            (&second["total"], &second["page"], &second["per_page"]),
            (&json!(3), &json!(2), &json!(2)),
            "{which}"
        );
        // The search is by name or email; sizes out of range are clamped.
        let found = owner
            .call(
                Method::GET,
                &at(org, "/members?q=OTHER.test&per_page=0"),
                None,
            )
            .await
            .json();
        assert_eq!(emails(&found), ["cy@other.test"], "{which}");
        assert_eq!(
            (&found["total"], &found["per_page"]),
            (&json!(1), &json!(1))
        );
        let nobody = owner
            .call(Method::GET, &at(org, "/members?q=nobody"), None)
            .await
            .json();
        assert_eq!((emails(&nobody).len(), &nobody["total"]), (0, &json!(0)));
        assert_eq!(bob.email, "bob@example.com");
    }
}

#[tokio::test]
async fn descriptions_are_for_admins_and_names_for_owners() {
    let (world, mut received) = mail_world().await;
    let (mut owner, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    let (mut admin, _) = member(
        &world,
        &mut received,
        &mut owner,
        org,
        "bob@example.com",
        "admin",
    )
    .await;
    let made = owner.call(Method::GET, &at(org, ""), None).await.json();
    assert_eq!(
        (&made["description"], &made["logo"]),
        (&json!(""), &Value::Null)
    );

    // An admin describes it; an empty slug is no change of address.
    let described = admin
        .call(
            Method::PATCH,
            &at(org, ""),
            Some(json!({"description": "  Rockets and anvils  ", "slug": "  "})),
        )
        .await;
    assert_eq!(described.status, StatusCode::OK, "{:?}", described.json());
    assert_eq!(described.json()["description"], "Rockets and anvils");
    assert_eq!(described.json()["slug"], "acme");
    // Not the name or the address, alone or beside a description.
    for body in [
        json!({"name": "Mine"}),
        json!({"slug": "mine"}),
        json!({"name": "Mine", "description": "Taken over"}),
    ] {
        let refused = admin.call(Method::PATCH, &at(org, ""), Some(body)).await;
        assert_eq!(
            problem(&refused, StatusCode::FORBIDDEN)["detail"],
            "Only owners can change the name or the address."
        );
    }
    let same = owner.call(Method::GET, &at(org, ""), None).await.json();
    assert_eq!(
        (&same["name"], &same["slug"], &same["description"]),
        (&json!("Acme"), &json!("acme"), &json!("Rockets and anvils"))
    );

    // Too long, or on several lines.
    for bad in ["a".repeat(281), "two\nlines".to_string()] {
        let refused = owner
            .call(
                Method::PATCH,
                &at(org, ""),
                Some(json!({ "description": bad })),
            )
            .await;
        assert_eq!(
            problem(&refused, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["description"],
            "Use at most 280 characters on one line."
        );
    }
    // An owner changes all three; an empty description clears it.
    let all = owner
        .call(
            Method::PATCH,
            &at(org, ""),
            Some(json!({"name": "Acme Inc", "slug": "acme-inc", "description": ""})),
        )
        .await
        .json();
    assert_eq!(
        (&all["name"], &all["slug"], &all["description"]),
        (&json!("Acme Inc"), &json!("acme-inc"), &json!(""))
    );
    let history = owner
        .call(Method::GET, &at(org, "/history"), None)
        .await
        .json();
    let last = history["items"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(
        (&last["description"], &last["logo_hash"], &last["name"]),
        (&json!(""), &Value::Null, &json!("Acme Inc"))
    );
    assert_eq!(history["items"][1]["description"], "Rockets and anvils");
    // The list of workspaces carries both.
    let listed = owner
        .call(Method::GET, "/api/v1/workspaces", None)
        .await
        .json();
    assert_eq!(listed["items"][0]["description"], "");
    assert_eq!(listed["items"][1]["logo"], Value::Null);
    let deleted = owner.call(Method::DELETE, &at(org, ""), None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let gone = owner
        .call(Method::GET, "/api/v1/organizations/deleted", None)
        .await
        .json();
    assert_eq!(
        (&gone["items"][0]["description"], &gone["items"][0]["logo"]),
        (&json!(""), &Value::Null)
    );
}

#[tokio::test]
async fn logos_are_images_by_their_bytes() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut owner, _) = world.signed_in("ada@example.com", Role::Member).await;
        let org = create(&mut owner, "Acme").await;
        let none = owner.call(Method::GET, &at(org, "/logo"), None).await;
        problem(&none, StatusCode::NOT_FOUND);
        let nothing = owner.call(Method::DELETE, &at(org, "/logo"), None).await;
        problem(&nothing, StatusCode::NOT_FOUND);

        // Each format is served as what its bytes are, whatever the
        // upload called itself.
        let mut paths = Vec::new();
        for (bytes, sent_as, served_as) in [
            (PNG, "image/png", "image/png"),
            (JPEG, "text/html", "image/jpeg"),
            (WEBP, "image/svg+xml", "image/webp"),
            (PNG, "application/octet-stream", "image/png"),
        ] {
            let set = put_logo(&mut owner, org, sent_as, bytes).await;
            assert_eq!(set.status, StatusCode::OK, "{which}: {:?}", set.json());
            let path = set.json()["logo"].as_str().unwrap().to_string();
            let hash = hywarp_auth::digest_hex(bytes);
            assert_eq!(
                path,
                format!(
                    "/api/v1/organizations/{org}/logo?v={}",
                    hash.get(..16).unwrap()
                ),
                "{which}"
            );
            let got = owner.call(Method::GET, &path, None).await;
            assert_eq!(got.status, StatusCode::OK, "{which}");
            assert_eq!(got.bytes, bytes, "{which}");
            assert_eq!(got.header(header::CONTENT_TYPE), served_as, "{which}");
            assert_eq!(
                got.header(header::CONTENT_SECURITY_POLICY),
                "default-src 'none'; sandbox"
            );
            assert_eq!(got.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
            assert_eq!(got.header(header::CACHE_CONTROL), "no-store");
            assert_eq!(
                got.headers["cross-origin-resource-policy"], "same-origin",
                "{which}"
            );
            paths.push(path);
        }
        // The same image again has the same address; another, another.
        assert_eq!(paths[0], paths[3], "{which}");
        assert_ne!(paths[0], paths[1], "{which}");
        let listed = owner
            .call(Method::GET, "/api/v1/workspaces", None)
            .await
            .json();
        assert_eq!(listed["items"][1]["logo"], paths[3].as_str(), "{which}");

        // Refused, whatever they call themselves, and the logo stays.
        let mut large = PNG.to_vec();
        large.resize(LOGO_MAX + 1, 0);
        let refused: [(&[u8], &str); 6] = [
            (SVG, "image/svg+xml"),
            (SVG, "image/png"),
            (HTML, "image/png"),
            (b"GIF89a\x01\0\x01\0", "image/gif"),
            (b"", "image/png"),
            (&large, "image/png"),
        ];
        for (bytes, sent_as) in refused {
            let answer = put_logo(&mut owner, org, sent_as, bytes).await;
            assert_eq!(
                problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["logo"],
                "Use a PNG, JPEG or WebP image of at most 256 KiB.",
                "{which}: {sent_as}"
            );
        }
        let kept = owner.call(Method::GET, &at(org, "/logo"), None).await;
        assert_eq!(kept.bytes, PNG, "{which}");
        // The largest logo is taken; anything past one byte more is not
        // even read.
        large.truncate(LOGO_MAX);
        let largest = put_logo(&mut owner, org, "image/png", &large).await;
        assert_eq!(largest.status, StatusCode::OK, "{which}");
        large.resize(LOGO_MAX + 2, 0);
        let too_large = put_logo(&mut owner, org, "image/png", &large).await;
        problem(&too_large, StatusCode::PAYLOAD_TOO_LARGE);
        let kept = owner.call(Method::GET, &at(org, "/logo"), None).await;
        assert_eq!(kept.bytes.len(), LOGO_MAX, "{which}");

        // Removed, once.
        let removed = owner.call(Method::DELETE, &at(org, "/logo"), None).await;
        assert_eq!(removed.status, StatusCode::NO_CONTENT, "{which}");
        let again = owner.call(Method::DELETE, &at(org, "/logo"), None).await;
        problem(&again, StatusCode::NOT_FOUND);
        problem(
            &owner.call(Method::GET, &at(org, "/logo"), None).await,
            StatusCode::NOT_FOUND,
        );
        let now = owner.call(Method::GET, &at(org, ""), None).await.json();
        assert_eq!(now["logo"], Value::Null, "{which}");

        // A personal workspace has no logo, and a deleted organization
        // serves none.
        let personal = listed["items"][0]["id"].as_i64().unwrap();
        problem(
            &put_logo(&mut owner, personal, "image/png", PNG).await,
            StatusCode::NOT_FOUND,
        );
        for method in [Method::GET, Method::DELETE] {
            problem(
                &owner.call(method, &at(personal, "/logo"), None).await,
                StatusCode::NOT_FOUND,
            );
        }
        put_logo(&mut owner, org, "image/png", PNG).await;
        owner.call(Method::DELETE, &at(org, ""), None).await;
        problem(
            &owner.call(Method::GET, &at(org, "/logo"), None).await,
            StatusCode::NOT_FOUND,
        );
        // Without signing in there is nothing to see.
        let mut stranger = world.client();
        problem(
            &stranger.call(Method::GET, &at(org, "/logo"), None).await,
            StatusCode::UNAUTHORIZED,
        );
    }
}

#[tokio::test]
async fn invitations_are_sent_again_with_a_new_link() {
    for (world, mut received) in mail_worlds().await {
        let which = world.engine();
        let (mut owner, _) = world.signed_in("ada@example.com", Role::Member).await;
        let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
        let org = create(&mut owner, "Acme").await;
        let sent = invite(&mut owner, org, "bob@example.com", "member").await;
        let invitation = id_of(&sent);
        // By email only: the inviter never sees the link.
        assert_eq!(
            (
                &sent.json()["send_status"],
                &sent.json()["sent_at"],
                &sent.json()["link"]
            ),
            (&json!("pending"), &json!(START), &Value::Null),
            "{which}"
        );
        let first = token_in(&next_mail(&mut received).await, "/invite");
        assert_eq!(settled(&world, invitation).await, "sent", "{which}");

        pass_days(&world, &mut [&mut owner, &mut bob], 3).await;
        let path = at(org, &format!("/invitations/{invitation}/resend"));
        let again = owner.call(Method::POST, &path, None).await;
        assert_eq!(again.status, StatusCode::OK, "{which}: {:?}", again.json());
        let now = START + 3 * 86_400;
        assert_eq!(
            again.json(),
            json!({
                "id": invitation, "workspace_id": org, "email": "bob@example.com",
                "role": "member", "created_at": START, "created_by": sent.json()["created_by"],
                "expires_at": now + 7 * 86_400, "sent_at": now, "send_status": "pending",
                "link": null,
            }),
            "{which}"
        );
        let mail = next_mail(&mut received).await;
        assert!(mail.contains("To: bob@example.com"), "{mail}");
        assert!(
            mail.contains("Subject: You are invited to an organization"),
            "{mail}"
        );
        assert!(mail.contains("invited you to join Acme on"), "{mail}");
        let second = token_in(&mail, "/invite");
        assert_ne!(first, second, "{which}");
        assert_eq!(settled(&world, invitation).await, "sent", "{which}");
        // The link sent first stops working; the new one works for a
        // week from now.
        problem(&lookup(&mut bob, &first).await, StatusCode::BAD_REQUEST);
        problem(&accept(&mut bob, &first).await, StatusCode::BAD_REQUEST);
        let found = lookup(&mut bob, &second).await;
        assert_eq!(found.json()["expires_at"], now + 7 * 86_400, "{which}");
        let listed = owner
            .call(Method::GET, &at(org, "/invitations"), None)
            .await
            .json();
        assert_eq!(
            (
                &listed["items"][0]["send_status"],
                &listed["items"][0]["sent_at"],
                &listed["items"][0]["link"],
                &listed["total"],
                &listed["page"],
                &listed["per_page"],
            ),
            (
                &json!("sent"),
                &json!(now),
                &Value::Null,
                &json!(1),
                &json!(1),
                &json!(20)
            ),
            "{which}"
        );

        // An expired invitation comes back to life.
        pass_days(&world, &mut [&mut owner, &mut bob], 8).await;
        problem(&lookup(&mut bob, &second).await, StatusCode::BAD_REQUEST);
        let revived = owner.call(Method::POST, &path, None).await;
        assert_eq!(revived.status, StatusCode::OK, "{which}");
        let third = token_in(&next_mail(&mut received).await, "/invite");
        let joined = accept(&mut bob, &third).await;
        assert_eq!(joined.status, StatusCode::OK, "{which}");
        // Accepted: nothing to send again.
        problem(
            &owner.call(Method::POST, &path, None).await,
            StatusCode::NOT_FOUND,
        );
    }
}

#[tokio::test]
async fn resending_is_checked_and_limited() {
    let (world, mut received) = mail_world().await;
    let (mut owner, _) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    let other = create(&mut owner, "Other").await;
    let resend = |org: i64, id: i64| at(org, &format!("/invitations/{id}/resend"));

    // Three times in fifteen minutes, then not until the first of them is
    // that old; other invitations are not held up.
    let one = id_of(&invite(&mut owner, org, "one@example.com", "viewer").await);
    let two = id_of(&invite(&mut owner, org, "two@example.com", "viewer").await);
    for _ in 0..3 {
        world.clock.advance(60);
        let answer = owner.call(Method::POST, &resend(org, one), None).await;
        assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    }
    world.clock.advance(60);
    let limited = owner.call(Method::POST, &resend(org, one), None).await;
    problem(&limited, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.header(header::RETRY_AFTER), "720");
    let free = owner.call(Method::POST, &resend(org, two), None).await;
    assert_eq!(free.status, StatusCode::OK);
    world.clock.advance(719);
    problem(
        &owner.call(Method::POST, &resend(org, one), None).await,
        StatusCode::TOO_MANY_REQUESTS,
    );
    world.clock.advance(1);
    let later = owner.call(Method::POST, &resend(org, one), None).await;
    assert_eq!(later.status, StatusCode::OK);
    // Two first sends and five repeats went out, and nothing else.
    for _ in 0..7 {
        next_mail(&mut received).await;
    }
    assert!(received.try_recv().is_err());

    // Not another organization's invitation, a revoked one or none.
    problem(
        &owner.call(Method::POST, &resend(other, two), None).await,
        StatusCode::NOT_FOUND,
    );
    problem(
        &owner.call(Method::POST, &resend(org, 9999), None).await,
        StatusCode::NOT_FOUND,
    );
    let revoked = owner
        .call(
            Method::DELETE,
            &at(org, &format!("/invitations/{two}")),
            None,
        )
        .await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT);
    problem(
        &owner.call(Method::POST, &resend(org, two), None).await,
        StatusCode::NOT_FOUND,
    );

    // An expired invitation that was replaced, then whose email joined.
    world.clock.advance(3600);
    let old = id_of(&invite(&mut owner, org, "bob@example.com", "viewer").await);
    next_mail(&mut received).await;
    pass_days(&world, &mut [&mut owner, &mut bob], 8).await;
    let token = invite_token(&mut owner, &mut received, org, "bob@example.com", "member").await;
    let replaced = owner.call(Method::POST, &resend(org, old), None).await;
    assert_eq!(
        problem(&replaced, StatusCode::CONFLICT)["detail"],
        "That email has a newer invitation. Revoke this one."
    );
    assert_eq!(accept(&mut bob, &token).await.status, StatusCode::OK);
    let joined = owner.call(Method::POST, &resend(org, old), None).await;
    assert_eq!(
        problem(&joined, StatusCode::CONFLICT)["detail"],
        "That email is already a member."
    );
    assert!(received.try_recv().is_err());

    // An admin sends an invitation to admin again, not one to owner.
    world.clock.advance(3600);
    let (mut admin, _) = member(
        &world,
        &mut received,
        &mut owner,
        org,
        "cy@example.com",
        "admin",
    )
    .await;
    let peer = id_of(&invite(&mut owner, org, "peer@example.com", "admin").await);
    let boss = id_of(&invite(&mut owner, org, "boss@example.com", "owner").await);
    let allowed = admin.call(Method::POST, &resend(org, peer), None).await;
    assert_eq!(allowed.status, StatusCode::OK);
    let refused = admin.call(Method::POST, &resend(org, boss), None).await;
    assert_eq!(
        problem(&refused, StatusCode::FORBIDDEN)["detail"],
        "Only owners can send an invitation to owner again."
    );
}

/// Sending again spends the sender's own budget of invitations too.
#[tokio::test]
async fn resending_counts_as_inviting() {
    let (world, _received) = mail_world().await;
    let (mut owner, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    let mut ids = Vec::new();
    for n in 0..18 {
        let email = format!("guest{n}@example.com");
        ids.push(id_of(&invite(&mut owner, org, &email, "viewer").await));
    }
    // The list comes in pages, newest first.
    let page = owner
        .call(
            Method::GET,
            &at(org, "/invitations?page=2&per_page=5"),
            None,
        )
        .await
        .json();
    assert_eq!(
        (&page["items"][0]["email"], &page["total"], &page["page"]),
        (&json!("guest12@example.com"), &json!(18), &json!(2))
    );
    assert_eq!(page["items"].as_array().unwrap().len(), 5);
    let resend = |id: i64| at(org, &format!("/invitations/{id}/resend"));
    for id in [ids[0], ids[1]] {
        let answer = owner.call(Method::POST, &resend(id), None).await;
        assert_eq!(answer.status, StatusCode::OK);
    }
    // Twenty went out: no repeat and no new invitation until the window
    // moves on.
    let limited = owner.call(Method::POST, &resend(ids[2]), None).await;
    problem(&limited, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.header(header::RETRY_AFTER), "900");
    problem(
        &invite(&mut owner, org, "late@example.com", "viewer").await,
        StatusCode::TOO_MANY_REQUESTS,
    );
    // A refused repeat did not count against its invitation.
    world.clock.advance(900);
    for _ in 0..3 {
        let answer = owner.call(Method::POST, &resend(ids[2]), None).await;
        assert_eq!(answer.status, StatusCode::OK);
    }
    problem(
        &owner.call(Method::POST, &resend(ids[2]), None).await,
        StatusCode::TOO_MANY_REQUESTS,
    );
}

#[tokio::test]
async fn an_email_that_cannot_be_sent_shows_as_failed() {
    // Nothing listens on port 1.
    let world = World::with_env(&[
        ("SMTP_URL", "smtp://127.0.0.1:1"),
        ("SMTP_FROM", "App <no-reply@example.com>"),
    ])
    .await;
    let (mut owner, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    capture_logs();
    let sent = invite(&mut owner, org, "bob@example.com", "viewer").await;
    assert_eq!(sent.status, StatusCode::CREATED);
    assert_eq!(sent.json()["send_status"], "pending");
    let invitation = id_of(&sent);
    assert_eq!(settled(&world, invitation).await, "failed");
    let lines = logged();
    assert!(
        lines.iter().any(|l| l.contains("invitation not sent")),
        "{lines:?}"
    );
    let listed = owner
        .call(Method::GET, &at(org, "/invitations"), None)
        .await
        .json();
    assert_eq!(listed["items"][0]["send_status"], "failed");
    // Sending again tries again.
    let path = at(org, &format!("/invitations/{invitation}/resend"));
    let again = owner.call(Method::POST, &path, None).await;
    assert_eq!(again.json()["send_status"], "pending");
    assert_eq!(settled(&world, invitation).await, "failed");
}

#[tokio::test]
async fn a_send_status_that_cannot_be_kept_is_logged() {
    let (world, mut received) = mail_world().await;
    let (mut owner, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    world
        .t
        .db
        .execute_raw_for_tests(fail("BEFORE UPDATE OF send_status ON invitations"))
        .await;
    capture_logs();
    let sent = invite(&mut owner, org, "bob@example.com", "viewer").await;
    assert_eq!(sent.status, StatusCode::CREATED);
    next_mail(&mut received).await;
    let mut lines = Vec::new();
    for _ in 0..500 {
        lines.extend(logged());
        capture_logs();
        if lines.iter().any(|l| l.contains("send status not kept")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        lines.iter().any(|l| l.contains("send status not kept")),
        "{lines:?}"
    );
    let found = world.t.db.invitation(id_of(&sent)).await.unwrap().unwrap();
    assert_eq!(found.send_status.as_deref(), Some("pending"));
}

/// An installation that sends no email hands the link to the inviter.
#[tokio::test]
async fn without_email_the_inviter_gets_the_link() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut owner, _) = world.signed_in("ada@example.com", Role::Member).await;
        let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
        let org = create(&mut owner, "Acme").await;
        let sent = invite(&mut owner, org, "bob@example.com", "member").await;
        assert_eq!(sent.status, StatusCode::CREATED, "{:?}", sent.json());
        let json = sent.json();
        assert_eq!(json["send_status"], "link", "{which}");
        let link = json["link"].as_str().unwrap().to_string();
        let (base, first) = link.split_once("/invite?token=").unwrap();
        assert_eq!(base, "http://127.0.0.1:8080", "{which}");
        assert_eq!(first.len(), 43, "{which}");
        assert_eq!(lookup(&mut bob, first).await.status, StatusCode::OK);
        // Shown once: the list never has it.
        let listed = owner
            .call(Method::GET, &at(org, "/invitations"), None)
            .await
            .json();
        assert_eq!(
            (
                &listed["items"][0]["send_status"],
                &listed["items"][0]["link"]
            ),
            (&json!("link"), &Value::Null),
            "{which}"
        );
        // A new link replaces the first.
        let path = at(org, &format!("/invitations/{}/resend", id_of(&sent)));
        let again = owner.call(Method::POST, &path, None).await;
        assert_eq!(again.status, StatusCode::OK, "{which}");
        assert_eq!(again.json()["send_status"], "link", "{which}");
        let link = again.json()["link"].as_str().unwrap().to_string();
        let second = link.split_once("/invite?token=").unwrap().1;
        assert_ne!(first, second, "{which}");
        problem(&lookup(&mut bob, first).await, StatusCode::BAD_REQUEST);
        // Still bound to the invited email.
        problem(&accept(&mut owner, second).await, StatusCode::FORBIDDEN);
        let joined = accept(&mut bob, second).await;
        assert_eq!(joined.status, StatusCode::OK, "{which}");
        assert_eq!(joined.json()["role"], "member", "{which}");
    }
}

#[tokio::test]
async fn ownership_is_handed_over() {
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
            "viewer",
        )
        .await;
        let (_, outsider) = world.signed_in("cy@example.com", Role::Member).await;
        let path = at(org, "/transfer");
        let to_self = ada
            .call(Method::POST, &path, Some(json!({ "user_id": ada_user.id })))
            .await;
        assert_eq!(
            problem(&to_self, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["user_id"],
            "You are an owner already. Choose another member.",
            "{which}"
        );
        let to_outsider = ada
            .call(Method::POST, &path, Some(json!({ "user_id": outsider.id })))
            .await;
        problem(&to_outsider, StatusCode::NOT_FOUND);
        let done = ada
            .call(Method::POST, &path, Some(json!({ "user_id": bob_user.id })))
            .await;
        assert_eq!(done.status, StatusCode::OK, "{which}: {:?}", done.json());
        assert_eq!(
            (&done.json()["id"], &done.json()["role"]),
            (&json!(org), &json!("admin")),
            "{which}"
        );
        let theirs = bob.call(Method::GET, &at(org, ""), None).await.json();
        assert_eq!(theirs["role"], "owner", "{which}");
        // No longer the first owner's to give.
        let late = ada
            .call(Method::POST, &path, Some(json!({ "user_id": bob_user.id })))
            .await;
        problem(&late, StatusCode::FORBIDDEN);
        let last = activity(&mut bob, org).await.pop().unwrap();
        assert_eq!(
            last,
            event(
                "ada@example.com",
                "organization.transferred",
                "bob@example.com"
            ),
            "{which}"
        );
    }
}

#[tokio::test]
async fn activity_is_the_organizations_own() {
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
            "member",
        )
        .await;
        let role = ada
            .call(
                Method::PATCH,
                &at(org, &format!("/members/{}", bob_user.id)),
                Some(json!({"role": "admin"})),
            )
            .await;
        assert_eq!(role.status, StatusCode::OK, "{which}");
        ada.call(
            Method::PATCH,
            &at(org, ""),
            Some(json!({"name": "Acme Inc", "description": "Rockets"})),
        )
        .await;
        put_logo(&mut ada, org, "image/png", PNG).await;
        ada.call(Method::DELETE, &at(org, "/logo"), None).await;
        let links = format!("/api/v1/workspaces/{org}/links");
        let link = ada
            .call(
                Method::POST,
                &links,
                Some(json!({
                    "target_url": "https://example.com/a", "slug": "promo", "tags": ["news"],
                })),
            )
            .await;
        assert_eq!(link.status, StatusCode::CREATED, "{:?}", link.json());
        let link = format!("/api/v1/links/{}", id_of(&link));
        ada.call(Method::PATCH, &link, Some(json!({"title": "Promo"})))
            .await;
        ada.call(Method::DELETE, &link, None).await;
        ada.call(Method::POST, &format!("{link}/restore"), None)
            .await;
        let carol = id_of(&invite(&mut ada, org, "carol@example.com", "viewer").await);
        ada.call(
            Method::POST,
            &at(org, &format!("/invitations/{carol}/resend")),
            None,
        )
        .await;
        ada.call(
            Method::DELETE,
            &at(org, &format!("/invitations/{carol}")),
            None,
        )
        .await;
        let csv = b"target_url\nhttps://example.com/b\nhttps://example.com/c\n".to_vec();
        let imported = ada
            .send(
                Method::POST,
                &format!("{links}.csv"),
                Some(("text/csv", csv)),
                &[],
            )
            .await;
        assert_eq!(imported.status, StatusCode::CREATED, "{which}");
        ada.call(
            Method::POST,
            &at(org, "/transfer"),
            Some(json!({ "user_id": bob_user.id })),
        )
        .await;

        // Elsewhere: another organization and a personal workspace.
        let beta = create(&mut bob, "Beta").await;
        let personal = bob
            .call(Method::GET, "/api/v1/workspaces", None)
            .await
            .json()["items"][0]["id"]
            .as_i64()
            .unwrap();
        for (workspace, slug) in [(beta, "beta-link"), (personal, "own-link")] {
            let made = bob
                .call(
                    Method::POST,
                    &format!("/api/v1/workspaces/{workspace}/links"),
                    Some(json!({"target_url": "https://example.com/elsewhere", "slug": slug})),
                )
                .await;
            assert_eq!(made.status, StatusCode::CREATED, "{which}");
        }
        let left = ada
            .call(
                Method::DELETE,
                &at(org, &format!("/members/{}", ada_user.id)),
                None,
            )
            .await;
        assert_eq!(left.status, StatusCode::NO_CONTENT, "{which}");

        let (a, b) = ("ada@example.com", "bob@example.com");
        assert_eq!(
            activity(&mut bob, org).await,
            [
                event(a, "organization.created", "Acme"),
                event(a, "invitation.created", "bob@example.com as member"),
                event(b, "member.joined", "bob@example.com"),
                event(a, "member.role_changed", "bob@example.com to admin"),
                event(a, "organization.updated", "name, description"),
                event(a, "organization.logo_set", "image/png"),
                event(a, "organization.logo_removed", ""),
                event(a, "link.created", "promo"),
                event(a, "tag.created", "news"),
                event(a, "link.updated", "promo"),
                event(a, "link.deleted", "promo"),
                event(a, "link.restored", "promo"),
                event(a, "invitation.created", "carol@example.com as viewer"),
                event(a, "invitation.resent", "carol@example.com"),
                event(a, "invitation.revoked", "carol@example.com"),
                event(a, "link.imported", "2 links"),
                event(a, "organization.transferred", "bob@example.com"),
                event(a, "member.left", "ada@example.com"),
            ],
            "{which}"
        );
        assert_eq!(
            activity(&mut bob, beta).await,
            [
                event(b, "organization.created", "Beta"),
                event(b, "link.created", "beta-link"),
            ],
            "{which}"
        );
        // Pages, newest first, and never an address.
        let page = bob
            .call(Method::GET, &at(org, "/activity?page=2&per_page=5"), None)
            .await
            .json();
        assert_eq!(
            (&page["total"], &page["page"], &page["per_page"]),
            (&json!(18), &json!(2), &json!(5)),
            "{which}"
        );
        let actions: Vec<&str> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["action"].as_str().unwrap())
            .collect();
        assert_eq!(
            actions,
            [
                "invitation.created",
                "link.restored",
                "link.deleted",
                "link.updated",
                "tag.created"
            ],
            "{which}"
        );
        let first = &page["items"][0];
        let mut keys: Vec<&str> = first
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "action",
                "created_at",
                "created_by",
                "created_by_email",
                "detail",
                "id",
                "target",
                "token_name"
            ],
            "{which}"
        );
        assert_eq!(first["target"], format!("invitation:{carol}"), "{which}");
        // A personal workspace has no such page, and whoever left reads
        // nothing any more.
        problem(
            &bob.call(Method::GET, &at(personal, "/activity"), None)
                .await,
            StatusCode::NOT_FOUND,
        );
        problem(
            &ada.call(Method::GET, &at(org, "/activity"), None).await,
            StatusCode::NOT_FOUND,
        );
    }
}

async fn world_user(world: &World, email: &str) -> i64 {
    let found = world.t.db.credentials_by_email(email).await.unwrap();
    found.unwrap().user.id
}

/// Organizations made and joined while signing up, and handed on when
/// their owner's account is deleted, are in the activity too; the site
/// admins' log keeps its shape.
#[tokio::test]
async fn sign_ups_and_successions_are_activity() {
    let world = World::new().await;
    let mut founder = world.client();
    let signed_up = founder
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            Some(json!({
                "name": "Ada", "email": "ada@example.com", "password": PASSWORD,
                "organization_name": "Acme",
            })),
        )
        .await;
    assert_eq!(
        signed_up.status,
        StatusCode::CREATED,
        "{:?}",
        signed_up.json()
    );
    let workspaces = founder
        .call(Method::GET, "/api/v1/workspaces", None)
        .await
        .json();
    let org = workspaces["items"][1]["id"].as_i64().unwrap();
    let sent = invite(&mut founder, org, "bob@example.com", "admin").await;
    let link = sent.json()["link"].as_str().unwrap().to_string();
    let token = link.split_once("token=").unwrap().1;
    let mut joiner = world.client();
    joiner.ip = "10.0.0.2";
    let joined = joiner
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            Some(json!({
                "name": "Bob", "email": "bob@example.com", "password": PASSWORD,
                "invitation": token,
            })),
        )
        .await;
    assert_eq!(joined.status, StatusCode::CREATED, "{:?}", joined.json());
    let (mut site_admin, _) = world.signed_in("root@example.com", Role::Admin).await;
    let ada = world_user(&world, "ada@example.com").await;
    let deleted = site_admin
        .call(Method::DELETE, &format!("/api/v1/users/{ada}"), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    let (a, b) = ("ada@example.com", "bob@example.com");
    assert_eq!(
        activity(&mut joiner, org).await,
        [
            event(a, "organization.created", "Acme"),
            event(a, "invitation.created", "bob@example.com as admin"),
            event(b, "member.joined", "bob@example.com"),
            event("root@example.com", "member.promoted", "-"),
        ]
    );
    // The site admins' log has them as before: no detail, no workspace.
    let audit = site_admin
        .call(Method::GET, "/api/v1/audit?per_page=3", None)
        .await
        .json();
    let mut keys: Vec<&str> = audit["items"][0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "action",
            "created_at",
            "created_by",
            "created_by_email",
            "id",
            "ip",
            "target",
            "token_name"
        ]
    );
}

#[tokio::test]
async fn settings_faults_and_races() {
    const POISON_MEMBERS: &str = "UPDATE workspace_members SET created_at = 'poison'";
    let ok = StatusCode::OK;
    let broken = StatusCode::INTERNAL_SERVER_ERROR;
    let hidden = StatusCode::NOT_FOUND;
    // A statement run before the call, the call, and its answer.
    let cases: Vec<(&'static str, Method, &str, StatusCode)> = vec![
        ("SELECT 1", Method::GET, "/members", ok),
        (POISON_MEMBERS, Method::GET, "/members", broken),
        ("DROP TABLE audit_events", Method::GET, "/activity", broken),
        (
            fail("BEFORE UPDATE OF logo ON workspaces"),
            Method::PUT,
            "/logo",
            broken,
        ),
        // Deleted between the check and the write.
        (
            skip("BEFORE UPDATE OF logo ON workspaces"),
            Method::PUT,
            "/logo",
            hidden,
        ),
        (
            fail("BEFORE UPDATE OF logo ON workspaces"),
            Method::DELETE,
            "/logo",
            broken,
        ),
        (
            skip("BEFORE UPDATE OF logo ON workspaces"),
            Method::DELETE,
            "/logo",
            hidden,
        ),
        // A type this server never wrote is not served.
        (
            "UPDATE workspaces SET logo_type = 'text/html'",
            Method::GET,
            "/logo",
            hidden,
        ),
        (
            "UPDATE workspaces SET logo_type = 'image/svg+xml'",
            Method::GET,
            "/logo",
            hidden,
        ),
        (
            fail("BEFORE UPDATE OF role ON workspace_members"),
            Method::POST,
            "/transfer",
            broken,
        ),
        // The new owner left between the check and the write.
        (
            skip("BEFORE UPDATE OF role ON workspace_members WHEN NEW.role = 'owner'"),
            Method::POST,
            "/transfer",
            StatusCode::CONFLICT,
        ),
        (
            fail("BEFORE UPDATE OF token_hash ON invitations"),
            Method::POST,
            "/invitations/{i}/resend",
            broken,
        ),
        // Accepted or revoked between the check and the write.
        (
            skip("BEFORE UPDATE OF token_hash ON invitations"),
            Method::POST,
            "/invitations/{i}/resend",
            hidden,
        ),
    ];
    for (statement, method, path, expected) in cases {
        let (world, mut received) = mail_world().await;
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let org = create(&mut ada, "Acme").await;
        let bob = member(
            &world,
            &mut received,
            &mut ada,
            org,
            "bob@example.com",
            "member",
        )
        .await
        .1
        .id;
        let invitation = id_of(&invite(&mut ada, org, "carol@example.com", "viewer").await);
        put_logo(&mut ada, org, "image/png", PNG).await;
        world.t.db.execute_raw_for_tests(statement).await;
        let path = at(org, &path.replace("{i}", &invitation.to_string()));
        let answer = if method == Method::PUT {
            put_logo(&mut ada, org, "image/png", JPEG).await
        } else if path.ends_with("/transfer") {
            ada.call(method.clone(), &path, Some(json!({ "user_id": bob })))
                .await
        } else {
            ada.call(method.clone(), &path, None).await
        };
        assert_eq!(
            answer.status,
            expected,
            "{statement}: {method} {path}: {:?}",
            answer.json()
        );
        if expected == StatusCode::CONFLICT {
            assert_eq!(
                answer.json()["detail"],
                "That member left in the meantime. Choose another member."
            );
            let still = ada.call(Method::GET, &at(org, ""), None).await.json();
            assert_eq!(still["role"], "owner");
        }
    }

    // No randomness: no token, so nothing is sent again or anew.
    let (world, _received) = mail_world().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create(&mut ada, "Acme").await;
    let invitation = id_of(&invite(&mut ada, org, "carol@example.com", "viewer").await);
    world.clock.break_randomness();
    let path = at(org, &format!("/invitations/{invitation}/resend"));
    problem(&ada.call(Method::POST, &path, None).await, broken);
    problem(
        &invite(&mut ada, org, "dan@example.com", "viewer").await,
        broken,
    );
}
