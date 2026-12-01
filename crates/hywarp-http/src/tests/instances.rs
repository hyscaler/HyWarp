// SPDX-License-Identifier: AGPL-3.0-or-later

//! Several servers on one database (docs/adr/0024-several-instances.md):
//! what one server does, the other sees. Each server here is an `App` with
//! a pool of its own, sharing nothing with the first but the database.

use super::links::{create as create_link, personal};
use super::organizations::{create as create_organization, invite};
use super::*;

fn wrong_login(email: &str) -> Option<Value> {
    Some(json!({"email": email, "password": "not the password at all"}))
}

#[tokio::test]
async fn a_session_made_on_one_server_works_on_the_other() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut client, ada) = world.signed_in("ada@example.com", Role::Member).await;
        client.router = router(world.twin().await);
        let session = client.call(Method::GET, "/api/v1/auth/session", None).await;
        assert_eq!(session.status, StatusCode::OK, "{which}");
        assert_eq!(session.json()["user"]["id"], ada.id);
        // A write with the CSRF token the first server gave.
        let mine = personal(&mut client).await;
        let made = create_link(
            &mut client,
            mine,
            json!({"slug": "go", "target_url": "https://e.example"}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        // Signing out on the second ends the session on the first.
        client.call(Method::POST, "/api/v1/auth/logout", None).await;
        let session_cookie = client.cookies.clone();
        let mut first = world.client();
        first.cookies = session_cookie;
        problem(
            &first.call(Method::GET, "/api/v1/auth/session", None).await,
            StatusCode::UNAUTHORIZED,
        );
    }
}

/// A blocked host reaches the other server within
/// [`crate::abuse::BLOCKLIST_CHECK_SECONDS`], and so does its removal.
#[tokio::test]
async fn a_host_blocked_on_one_server_is_refused_by_the_other_within_seconds() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
        let mine = personal(&mut admin).await;
        let made = create_link(
            &mut admin,
            mine,
            json!({"slug": "go", "target_url": "https://evil.example/x"}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        let mut other = Client::new(router(world.twin().await));
        let redirect =
            async |client: &mut Client| client.call(Method::GET, "/go", None).await.status;
        // The other server has its copy of the (empty) list now.
        assert_eq!(redirect(&mut other).await, StatusCode::FOUND, "{which}");

        let blocked = admin
            .call(
                Method::POST,
                "/api/v1/admin/blocked-hosts",
                Some(json!({"pattern": "evil.example"})),
            )
            .await;
        assert_eq!(blocked.status, StatusCode::CREATED, "{which}");
        // At once on the server that made the change.
        assert_eq!(redirect(&mut admin).await, StatusCode::GONE, "{which}");
        // The other keeps its copy for less than the check interval...
        world
            .clock
            .advance(crate::abuse::BLOCKLIST_CHECK_SECONDS - 1);
        assert_eq!(redirect(&mut other).await, StatusCode::FOUND, "{which}");
        // ...and then finds the new version.
        world.clock.advance(1);
        assert_eq!(redirect(&mut other).await, StatusCode::GONE, "{which}");

        // Lifting it reaches the other server the same way.
        let id = blocked.json()["id"].as_i64().unwrap();
        let path = format!("/api/v1/admin/blocked-hosts/{id}");
        let lifted = admin.call(Method::DELETE, &path, None).await;
        assert_eq!(lifted.status, StatusCode::NO_CONTENT, "{which}");
        assert_eq!(redirect(&mut other).await, StatusCode::GONE, "{which}");
        world.clock.advance(crate::abuse::BLOCKLIST_CHECK_SECONDS);
        assert_eq!(redirect(&mut other).await, StatusCode::FOUND, "{which}");
        // With no change, the next check keeps the copy it has.
        world.clock.advance(crate::abuse::BLOCKLIST_CHECK_SECONDS);
        assert_eq!(redirect(&mut other).await, StatusCode::FOUND, "{which}");
    }
}

/// A server that cannot read the blocklist's version answers `500` rather
/// than redirect on an old copy.
#[tokio::test]
async fn a_version_that_cannot_be_read_is_an_error() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let mine = personal(&mut admin).await;
    create_link(
        &mut admin,
        mine,
        json!({"slug": "go", "target_url": "https://e.example"}),
    )
    .await;
    assert_eq!(
        admin.call(Method::GET, "/go", None).await.status,
        StatusCode::FOUND
    );
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE blocklist_version RENAME TO gone")
        .await;
    world.clock.advance(crate::abuse::BLOCKLIST_CHECK_SECONDS);
    assert_eq!(
        admin.call(Method::GET, "/go", None).await.status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

/// Failed logins spread over both servers add up to one limit, and so do
/// the failures that make a CAPTCHA necessary (they are the same count).
#[tokio::test]
async fn failed_logins_on_both_servers_count_together() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        world.user("ada@example.com", Role::Member).await;
        let mut clients = [world.client(), Client::new(router(world.twin().await))];
        for attempt in 0..5 {
            let client = &mut clients[attempt % 2];
            let answer = client
                .call(
                    Method::POST,
                    "/api/v1/auth/login",
                    wrong_login("ada@example.com"),
                )
                .await;
            assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{which} {attempt}");
        }
        for client in &mut clients {
            let answer = client
                .call(
                    Method::POST,
                    "/api/v1/auth/login",
                    Some(json!({"email": "ada@example.com", "password": PASSWORD})),
                )
                .await;
            assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS, "{which}");
        }
        // The window ends for both at once.
        world.clock.advance(crate::limiter::WINDOW);
        let answer = clients[1]
            .call(
                Method::POST,
                "/api/v1/auth/login",
                Some(json!({"email": "ada@example.com", "password": PASSWORD})),
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{which}");
    }
}

/// Every shared limit fails closed: a database that cannot count attempts
/// refuses the request with a `500`.
#[tokio::test]
async fn shared_limits_that_cannot_be_read_refuse() {
    let (url, _received) = super::email::smtp_server().await;
    let world = World::with_env(&[
        ("SMTP_URL", &url),
        ("SMTP_FROM", "App <no-reply@example.com>"),
    ])
    .await;
    let (mut owner, ada) = world.signed_in("ada@example.com", Role::Member).await;
    let org = create_organization(&mut owner, "Acme").await;
    let sent = invite(&mut owner, org, "bob@example.com", "member").await;
    let invitation = sent.json()["id"].as_i64().unwrap();
    // A login waiting for its TOTP code.
    world
        .t
        .db
        .create_session(&hywarp_db::NewSession {
            token_hash: &hywarp_auth::token_hash("pending"),
            user_id: ada.id,
            csrf_token: "csrf",
            mfa_pending: true,
            now: START,
            expires_at: START + 300,
            ip: "10.0.0.1",
            user_agent: "",
        })
        .await
        .unwrap();
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE rate_limit_events RENAME TO gone")
        .await;
    let mut pending = world.client();
    pending
        .cookies
        .insert(cookies::SESSION.to_string(), "pending".to_string());
    let calls: [(&mut Client, &str, Option<Value>); 4] = [
        (
            &mut world.client(),
            "/api/v1/auth/login",
            wrong_login("ada@example.com"),
        ),
        (
            &mut world.client(),
            "/api/v1/auth/sign-up",
            Some(json!({"name": "Eve", "email": "eve@example.com", "password": PASSWORD})),
        ),
        (
            &mut pending,
            "/api/v1/auth/login/totp",
            Some(json!({"code": "123456"})),
        ),
        (
            &mut world.client(),
            "/api/v1/auth/password/forgot",
            Some(json!({"email": "ada@example.com"})),
        ),
    ];
    for (client, path, body) in calls {
        let answer = client.call(Method::POST, path, body).await;
        problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    }
    for (path, body) in [
        (
            format!("/api/v1/organizations/{org}/invitations"),
            Some(json!({"email": "carol@example.com", "role": "member"})),
        ),
        (
            format!("/api/v1/organizations/{org}/invitations/{invitation}/resend"),
            None,
        ),
    ] {
        let answer = owner.call(Method::POST, &path, body).await;
        problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    }
}

/// Past the limits, a login whose account cannot be read is a `500`.
#[tokio::test]
async fn a_login_whose_account_cannot_be_read() {
    let world = World::new().await;
    world.user("ada@example.com", Role::Member).await;
    world
        .t
        .db
        .execute_raw_for_tests(super::faults::fault::POISON_CREDENTIALS)
        .await;
    let answer = world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/login",
            wrong_login("ada@example.com"),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

/// The sweep stops at the first table it cannot clean.
#[tokio::test]
async fn a_sweep_that_cannot_delete_reports_it() {
    for table in ["sessions", "sso_pending", "rate_limit_events"] {
        let world = World::new().await;
        let sql: &'static str = format!("ALTER TABLE {table} RENAME TO gone").leak();
        world.t.db.execute_raw_for_tests(sql).await;
        assert!(world.app.sweep().await.is_err(), "{table}");
    }
}

/// The sweep removes the attempts no window counts any more, on every
/// engine, and counts them with the rest.
#[tokio::test]
async fn the_sweep_removes_old_attempts() {
    for world in World::every_engine(&[]).await {
        let mut client = world.client();
        client
            .call(
                Method::POST,
                "/api/v1/auth/login",
                wrong_login("x@example.com"),
            )
            .await;
        world.clock.advance(crate::limiter::WINDOW - 1);
        assert_eq!(world.app.sweep().await.unwrap(), 0, "{}", world.engine());
        world.clock.advance(1);
        // The address and the email.
        assert_eq!(world.app.sweep().await.unwrap(), 2, "{}", world.engine());
    }
}
