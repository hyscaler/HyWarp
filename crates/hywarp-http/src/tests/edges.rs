// SPDX-License-Identifier: AGPL-3.0-or-later

//! Values at the edge of a limit: where a page starts, the second a
//! session is refreshed, the last byte a request body may have.

use super::*;

async fn items(client: &mut Client, path: &str) -> Vec<Value> {
    let answer = client.call(Method::GET, path, None).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    answer.json()["items"].as_array().unwrap().clone()
}

#[tokio::test]
async fn a_later_page_starts_where_the_earlier_ones_end() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("admin@example.com", Role::Admin).await;
    let mut members = Vec::new();
    for n in 0..5 {
        let email = format!("member{n}@example.com");
        members.push(world.user(&email, Role::Member).await.id);
    }
    // Four of them deleted: enough users, deleted users and audit events
    // for a second page of two that differs from the first.
    for id in members.iter().take(4) {
        world.clock.advance(1);
        let gone = admin
            .call(Method::DELETE, &format!("/api/v1/users/{id}"), None)
            .await;
        assert_eq!(gone.status, StatusCode::NO_CONTENT);
    }
    world.user("late@example.com", Role::Member).await;
    world.user("later@example.com", Role::Member).await;
    for path in ["/api/v1/users", "/api/v1/users/deleted", "/api/v1/audit"] {
        let all = items(&mut admin, &format!("{path}?per_page=100")).await;
        assert!(all.len() >= 4, "{path}: {all:?}");
        let second = items(&mut admin, &format!("{path}?page=2&per_page=2")).await;
        assert_eq!(second, all[2..4], "{path}");
    }
}

#[tokio::test]
async fn page_numbers_are_kept_up_to_the_last_one_that_fits() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("admin@example.com", Role::Admin).await;
    for (asked, answered) in [
        ("8", 8),
        ("92233720368547758", 92_233_720_368_547_758_i64),
        ("92233720368547759", 92_233_720_368_547_758),
        ("9223372036854775807", 92_233_720_368_547_758),
    ] {
        let list = admin
            .call(
                Method::GET,
                &format!("/api/v1/users?page={asked}&per_page=100"),
                None,
            )
            .await;
        assert_eq!(list.status, StatusCode::OK, "{asked}");
        assert_eq!(list.json()["page"], answered, "{asked}");
        assert_eq!(list.json()["items"], json!([]), "{asked}");
    }
}

#[tokio::test]
async fn a_session_is_refreshed_once_more_than_an_hour_is_gained() {
    let world = World::with_env(&[("SESSION_TTL_HOURS", "2")]).await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    let hash = hywarp_auth::token_hash(client.cookies.get(cookies::SESSION).unwrap());
    for (seconds, expires_at) in [(3600, START + 7200), (1, START + 3601 + 7200)] {
        world.clock.advance(seconds);
        let answer = client.call(Method::GET, "/api/v1/auth/session", None).await;
        assert_eq!(answer.status, StatusCode::OK);
        let session = world.t.db.session(&hash, START).await.unwrap().unwrap();
        assert_eq!(session.expires_at, expires_at, "after {seconds} more");
    }
}

#[tokio::test]
async fn the_cookie_after_a_code_lasts_as_long_as_the_session() {
    const SECRET: &str = "JBSWY3DPEHPK3PXP";
    let world = World::with_env(&[("SESSION_TTL_HOURS", "2")]).await;
    let ada = world.user("ada@example.com", Role::Member).await;
    let change = hywarp_db::Change {
        at: START,
        by: None,
    };
    world
        .t
        .db
        .set_totp(ada.id, Some(SECRET), true, &change)
        .await
        .unwrap();
    let mut client = world.client();
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            Some(json!({"email": "ada@example.com", "password": PASSWORD})),
        )
        .await;
    assert_eq!(answer.json(), json!({"mfa_required": true}));
    world.clock.advance(40);
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login/totp",
            Some(json!({"code": super::api::code(SECRET, world.clock.now())})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    let cookie = answer.header(header::SET_COOKIE);
    assert!(
        cookie.split("; ").any(|part| part == "Max-Age=7200"),
        "{cookie}"
    );
}

/// A login whose JSON is exactly `bytes` long.
fn login_of(bytes: usize) -> Vec<u8> {
    let around = json!({"email": "", "password": "x"}).to_string().len();
    let body = json!({"email": "a".repeat(bytes - around), "password": "x"}).to_string();
    assert_eq!(body.len(), bytes);
    body.into_bytes()
}

#[tokio::test]
async fn a_body_may_have_64_kibibytes_and_not_one_byte_more() {
    let world = World::new().await;
    let mut client = world.client();
    // The largest one is read, and refused for what it says.
    for (bytes, status) in [
        (65_536, StatusCode::UNAUTHORIZED),
        (65_537, StatusCode::PAYLOAD_TOO_LARGE),
    ] {
        let body = Some(("application/json", login_of(bytes)));
        let answer = client
            .send(Method::POST, "/api/v1/auth/login", body, &[])
            .await;
        problem(&answer, status);
    }
}

#[tokio::test]
async fn only_clients_that_take_gzip_get_it() {
    let world = World::new().await;
    let mut client = world.client();
    for asset in hywarp_web::ASSETS {
        let Some(gzip) = asset.gzip else { continue };
        let path = format!("/{}", asset.path);
        for (accepts, zipped) in [
            ("gzip", true),
            ("deflate, gzip;q=0.5", true),
            ("br", false),
            ("identity, x-gzip", false),
        ] {
            let answer = client
                .call_with(Method::GET, &path, None, &[("accept-encoding", accepts)])
                .await;
            let (encoding, bytes) = if zipped {
                ("gzip", gzip)
            } else {
                ("", asset.bytes)
            };
            assert_eq!(
                answer.header(header::CONTENT_ENCODING),
                encoding,
                "{path} for {accepts}"
            );
            assert_eq!(answer.bytes, bytes, "{path} for {accepts}");
        }
    }
}
