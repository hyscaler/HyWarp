// SPDX-License-Identifier: AGPL-3.0-or-later

//! The audit log.

use super::faults::fault;
use super::*;

async fn actions(client: &mut Client) -> Vec<String> {
    let answer = client.call(Method::GET, "/api/v1/audit", None).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    answer.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn sign_ins_and_admin_actions_are_recorded() {
    let world = World::new().await;
    let mut stranger = world.client();
    stranger
        .call(
            Method::POST,
            "/api/v1/auth/login",
            Some(json!({"email": "nobody@example.com", "password": "nope"})),
        )
        .await;
    let (mut admin, ada) = world.signed_in("ada@example.com", Role::Admin).await;
    let created = admin
        .call(
            Method::POST,
            "/api/v1/users",
            Some(json!({"email": "bob@example.com", "name": "Bob", "role": "member", "password": PASSWORD})),
        )
        .await;
    let bob = created.json()["id"].as_i64().unwrap();
    let path = format!("/api/v1/users/{bob}");
    admin
        .call(Method::PATCH, &path, Some(json!({"name": "Robert"})))
        .await;
    admin.call(Method::DELETE, &path, None).await;
    admin
        .call(
            Method::POST,
            "/api/v1/me/password",
            Some(json!({"current_password": PASSWORD, "new_password": "another long password"})),
        )
        .await;
    assert_eq!(
        actions(&mut admin).await,
        [
            "password.changed",
            "user.deleted",
            "user.updated",
            "user.created",
            "login",
            "login.failed"
        ]
    );
    let answer = admin
        .call(Method::GET, "/api/v1/audit?per_page=1", None)
        .await;
    let json = answer.json();
    assert_eq!(json["total"], 6);
    assert_eq!(json["items"][0]["created_by"], ada.id);
    assert_eq!(json["items"][0]["created_by_email"], "ada@example.com");
    assert_eq!(json["items"][0]["ip"], "10.0.0.1");
    admin.call(Method::POST, "/api/v1/auth/logout", None).await;

    // Admins only.
    let (mut member, _) = world.signed_in("cy@example.com", Role::Member).await;
    let denied = member.call(Method::GET, "/api/v1/audit", None).await;
    problem(&denied, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_lost_event_does_not_undo_the_action() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    world.t.db.execute_raw_for_tests(fault::INSERT_EVENT).await;
    let answer = admin
        .call(Method::PATCH, "/api/v1/me", Some(json!({"name": "Ada"})))
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let out = admin.call(Method::POST, "/api/v1/auth/logout", None).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn the_log_fails_when_the_database_does() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    world
        .t
        .db
        .execute_raw_for_tests("DROP TABLE audit_events")
        .await;
    let answer = admin.call(Method::GET, "/api/v1/audit", None).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}
