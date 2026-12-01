// SPDX-License-Identifier: AGPL-3.0-or-later

//! Link defaults and organization tokens when the database fails in the
//! middle of a request, or the server is not set up yet: a `500` or `503`,
//! never a half-done write.

use super::link_defaults::at;
use super::organizations::create;
use super::*;

fn leak(sql: String) -> &'static str {
    sql.leak()
}

async fn with(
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
async fn organization_tokens_before_setup() {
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
            "/api/v1/workspaces/1/links",
            None,
            &[("authorization", "Bearer hywarp-org_x")],
        )
        .await;
    problem(&answer, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn token_writes_failing() {
    let world = World::new().await;
    let (mut owner, _) = world.signed_in("owner@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    let body = || Some(json!({"name": "Deploy", "role": "member"}));
    let made = owner.call(Method::POST, &at(org, "/tokens"), body()).await;
    let secret = made.json()["token"].as_str().unwrap().to_string();
    let id = made.json()["id"].as_i64().unwrap();
    let db = &world.t.db;
    let links = format!("/api/v1/workspaces/{org}/links");
    // The token cannot be written.
    db.execute_raw_for_tests(
        "CREATE TRIGGER f BEFORE INSERT ON organization_tokens \
         BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    let answer = owner.call(Method::POST, &at(org, "/tokens"), body()).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    db.execute_raw_for_tests("DROP TRIGGER f").await;
    // Its last use cannot be written.
    db.execute_raw_for_tests(
        "CREATE TRIGGER f BEFORE UPDATE OF last_used_at ON organization_tokens \
         BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    let answer = with(&world, &secret, Method::GET, &links, None).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    db.execute_raw_for_tests("DROP TRIGGER f").await;
    // It cannot be revoked.
    db.execute_raw_for_tests(
        "CREATE TRIGGER f BEFORE UPDATE OF deleted_at ON organization_tokens \
         BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    let path = at(org, &format!("/tokens/{id}"));
    let answer = owner.call(Method::DELETE, &path, None).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    db.execute_raw_for_tests("DROP TRIGGER f").await;
    // No randomness: no token.
    world.clock.break_randomness();
    let answer = owner.call(Method::POST, &at(org, "/tokens"), body()).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    // It cannot be read: neither the token nor the list.
    db.execute_raw_for_tests(leak(format!(
        "UPDATE organization_tokens SET created_at = 'poison' WHERE id = {id}"
    )))
    .await;
    let answer = with(&world, &secret, Method::GET, &links, None).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    let answer = owner.call(Method::GET, &at(org, "/tokens"), None).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn link_defaults_failing() {
    let world = World::new().await;
    let (mut owner, _) = world.signed_in("owner@example.com", Role::Member).await;
    let org = create(&mut owner, "Acme").await;
    let db = &world.t.db;
    let links = format!("/api/v1/workspaces/{org}/links");
    let made = owner
        .call(
            Method::POST,
            &links,
            Some(json!({"target_url": "https://e.com", "slug": "kept"})),
        )
        .await;
    let link = made.json()["id"].as_i64().unwrap();
    let defaults =
        || Some(json!({"expiry_days": 7, "mobile_only": true, "members_custom_slugs": false}));
    // The defaults cannot be written.
    db.execute_raw_for_tests(
        "CREATE TRIGGER f BEFORE UPDATE OF default_mobile_only ON workspaces \
         BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    let answer = owner
        .call(Method::PUT, &at(org, "/link-defaults"), defaults())
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    db.execute_raw_for_tests("DROP TRIGGER f").await;
    // The organization went away between the check and the write.
    db.execute_raw_for_tests(
        "CREATE TRIGGER f BEFORE UPDATE OF default_mobile_only ON workspaces \
         BEGIN SELECT RAISE(IGNORE); END",
    )
    .await;
    let answer = owner
        .call(Method::PUT, &at(org, "/link-defaults"), defaults())
        .await;
    problem(&answer, StatusCode::NOT_FOUND);
    db.execute_raw_for_tests("DROP TRIGGER f").await;
    // The defaults cannot be read: creating, changing a slug and
    // importing fail.
    db.execute_raw_for_tests(leak(format!(
        "UPDATE workspaces SET default_expiry_days = 'poison' WHERE id = {org}"
    )))
    .await;
    let answer = owner
        .call(
            Method::POST,
            &links,
            Some(json!({"target_url": "https://e.com"})),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    let answer = owner
        .call(
            Method::PATCH,
            &format!("/api/v1/links/{link}"),
            Some(json!({"slug": "renamed"})),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    let answer = owner
        .send(
            Method::POST,
            &format!("{links}.csv"),
            Some(("text/csv", b"target_url\nhttps://e.com\n".to_vec())),
            &[],
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}
