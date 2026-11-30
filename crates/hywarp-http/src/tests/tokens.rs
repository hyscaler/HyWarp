// SPDX-License-Identifier: AGPL-3.0-or-later

//! Personal API tokens.

use super::*;

/// A client that sends only `token`: no cookies, no CSRF token.
fn with_token(world: &World, token: &str) -> (Client, String) {
    (world.client(), format!("Bearer {token}"))
}

async fn make(client: &mut Client, body: Value) -> Answer {
    client
        .call(Method::POST, "/api/v1/me/tokens", Some(body))
        .await
}

#[tokio::test]
async fn tokens_act_as_their_owner() {
    let world = World::new().await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Admin).await;
    let made = make(&mut ada, json!({"name": "Deploy", "expires_in_days": 30})).await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    let json = made.json();
    let token = json["token"].as_str().unwrap().to_string();
    assert!(token.starts_with(crate::tokens::TOKEN_PREFIX));
    assert_eq!(json["prefix"], token.chars().take(12).collect::<String>());
    assert_eq!(json["expires_at"], START + 30 * 86_400);
    assert_eq!(json["user_email"], "ada@example.com");

    // The token works without cookies or CSRF, and its use is recorded.
    let (mut script, bearer) = with_token(&world, &token);
    let me = script
        .call_with(
            Method::GET,
            "/api/v1/users",
            None,
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(me.status, StatusCode::OK, "{:?}", me.json());
    let renamed = script
        .call_with(
            Method::PATCH,
            "/api/v1/me",
            Some(json!({"name": "Ada"})),
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK);
    // Used again within the minute: the last use is not written again.
    world.clock.advance(30);
    script
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", &bearer)],
        )
        .await;
    let listed = ada.call(Method::GET, "/api/v1/me/tokens", None).await;
    assert_eq!(listed.json()["items"][0]["last_used_at"], START);
    assert!(listed.json()["items"][0].get("token").is_none());
    // A full minute after the recorded use, the next one is written.
    world.clock.advance(30);
    script
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", &bearer)],
        )
        .await;
    let listed = ada.call(Method::GET, "/api/v1/me/tokens", None).await;
    assert_eq!(listed.json()["items"][0]["last_used_at"], START + 60);

    // A token cannot make more tokens.
    let refused = script
        .call_with(
            Method::POST,
            "/api/v1/me/tokens",
            Some(json!({"name": "More"})),
            &[("authorization", &bearer)],
        )
        .await;
    problem(&refused, StatusCode::FORBIDDEN);

    // Admins see and revoke anyone's.
    let all = ada.call(Method::GET, "/api/v1/tokens", None).await;
    let id = all.json()["items"][0]["id"].as_i64().unwrap();
    assert_eq!(all.json()["items"][0]["user_id"], ada_user.id);
    let gone = ada
        .call(Method::DELETE, &format!("/api/v1/tokens/{id}"), None)
        .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    let again = ada
        .call(Method::DELETE, &format!("/api/v1/tokens/{id}"), None)
        .await;
    problem(&again, StatusCode::NOT_FOUND);
    let after = script
        .call_with(
            Method::GET,
            "/api/v1/users",
            None,
            &[("authorization", &bearer)],
        )
        .await;
    problem(&after, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn token_rules() {
    let world = World::new().await;
    let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
    let bad = make(&mut bob, json!({"name": "", "expires_in_days": 1})).await;
    assert!(problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["name"].is_string());
    let bad = make(&mut bob, json!({"name": "X", "expires_in_days": 0})).await;
    assert!(
        problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["expires_in_days"].is_string()
    );
    let forever = make(&mut bob, json!({"name": "Forever"})).await;
    assert_eq!(forever.json()["expires_at"], Value::Null);
    let id = forever.json()["id"].as_i64().unwrap();
    let token = forever.json()["token"].as_str().unwrap().to_string();

    // Members see their own tokens, not everyone's.
    let denied = bob.call(Method::GET, "/api/v1/tokens", None).await;
    problem(&denied, StatusCode::FORBIDDEN);
    // Another user cannot revoke it through their own list.
    let (mut cy, _) = world.signed_in("cy@example.com", Role::Member).await;
    let not_theirs = cy
        .call(Method::DELETE, &format!("/api/v1/me/tokens/{id}"), None)
        .await;
    problem(&not_theirs, StatusCode::NOT_FOUND);

    // Unknown, expired and disabled owners' tokens are refused.
    let (mut stranger, _) = with_token(&world, "hywarp_nope");
    let refused = stranger
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", "Bearer hywarp_nope")],
        )
        .await;
    problem(&refused, StatusCode::UNAUTHORIZED);
    let bearer = format!("Bearer {token}");
    let patch = hywarp_db::UserPatch {
        disabled: Some(true),
        ..hywarp_db::UserPatch::default()
    };
    let bob_id = forever.json()["user_id"].as_i64().unwrap();
    let change = hywarp_db::Change {
        at: START,
        by: None,
    };
    world
        .t
        .db
        .update_user(bob_id, &patch, &change)
        .await
        .unwrap();
    let refused = stranger
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", &bearer)],
        )
        .await;
    problem(&refused, StatusCode::UNAUTHORIZED);
    let mine = bob
        .call(Method::DELETE, &format!("/api/v1/me/tokens/{id}"), None)
        .await;
    problem(&mine, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn tokens_and_the_two_factor_policy() {
    let world = World::with_policy(TotpPolicy::Everyone).await;
    let user = world.user("ada@example.com", Role::Member).await;
    // A token made before the policy covered her stops at the policy too.
    let made = world
        .t
        .db
        .create_api_token(&hywarp_db::NewApiToken {
            user_id: user.id,
            name: "Old",
            token_hash: &hywarp_auth::token_hash("hywarp_old"),
            prefix: "hywarp_old",
            expires_at: None,
            now: START,
        })
        .await
        .unwrap();
    let mut script = world.client();
    let answer = script
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", "Bearer hywarp_old")],
        )
        .await;
    problem(&answer, StatusCode::FORBIDDEN);
    assert!(made.id > 0);
}

#[tokio::test]
async fn token_failures() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let made = make(&mut ada, json!({"name": "T"})).await;
    let bearer = format!("Bearer {}", made.json()["token"].as_str().unwrap());
    // Recording the use fails.
    world
        .t
        .db
        .execute_raw_for_tests(
            "CREATE TRIGGER f BEFORE UPDATE OF last_used_at ON api_tokens BEGIN SELECT RAISE(ABORT, 'fault'); END",
        )
        .await;
    let answer = world
        .client()
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", &bearer)],
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    // No randomness for a new token.
    world.clock.break_randomness();
    let answer = make(&mut ada, json!({"name": "U"})).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn token_storage_failures() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Admin).await;
    world
        .t
        .db
        .execute_raw_for_tests("DROP TABLE api_tokens")
        .await;
    for (method, path) in [
        (Method::GET, "/api/v1/me/tokens"),
        (Method::GET, "/api/v1/tokens"),
        (Method::DELETE, "/api/v1/tokens/1"),
    ] {
        let answer = ada.call(method, path, None).await;
        problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    }
    let answer = make(&mut ada, json!({"name": "T"})).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    let answer = world
        .client()
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", "Bearer x")],
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn tokens_before_setup_and_with_a_broken_owner() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::setup(
        dir.path().into(),
        HashMap::new(),
        "secret".into(),
        Runtime::system(),
    );
    let answer = Client::new(router(app))
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", "Bearer x")],
        )
        .await;
    problem(&answer, StatusCode::SERVICE_UNAVAILABLE);

    // The owner cannot be read.
    let world = World::new().await;
    let (mut ada, user) = world.signed_in("ada@example.com", Role::Admin).await;
    let made = make(&mut ada, json!({"name": "T"})).await;
    let bearer = format!("Bearer {}", made.json()["token"].as_str().unwrap());
    let poison: &'static str = format!(
        "UPDATE users SET created_at = 'poison' WHERE id = {}",
        user.id
    )
    .leak();
    world.t.db.execute_raw_for_tests(poison).await;
    let answer = world
        .client()
        .call_with(
            Method::GET,
            "/api/v1/me/tokens",
            None,
            &[("authorization", &bearer)],
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}
