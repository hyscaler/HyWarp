// SPDX-License-Identifier: AGPL-3.0-or-later

//! Deleted users and restoring them (ADR 0009).

use super::faults::fault;
use super::*;

#[tokio::test]
async fn deleted_users_can_be_restored() {
    let world = World::new().await;
    let (mut admin, ada) = world.signed_in("ada@example.com", Role::Admin).await;
    let bob = world.user("bob@example.com", Role::Member).await;
    let gone = admin
        .call(Method::DELETE, &format!("/api/v1/users/{}", bob.id), None)
        .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);

    let deleted = admin
        .call(Method::GET, "/api/v1/users/deleted?per_page=5", None)
        .await;
    assert_eq!(deleted.status, StatusCode::OK);
    let json = deleted.json();
    assert_eq!(json["total"], 1);
    assert_eq!(json["items"][0]["user"]["email"], "bob@example.com");
    assert_eq!(json["items"][0]["deleted_at"], START);
    assert_eq!(json["items"][0]["deleted_by"], ada.id);

    // A new Bob takes the email: the old one cannot come back yet.
    let mut new_bob = world.user("bob@example.com", Role::Member).await;
    let restore = format!("/api/v1/users/{}/restore", bob.id);
    let refused = admin.call(Method::POST, &restore, None).await;
    problem(&refused, StatusCode::CONFLICT);
    admin
        .call(
            Method::DELETE,
            &format!("/api/v1/users/{}", new_bob.id),
            None,
        )
        .await;
    new_bob.id = bob.id;

    let restored = admin.call(Method::POST, &restore, None).await;
    assert_eq!(restored.status, StatusCode::OK);
    assert_eq!(restored.json()["id"], new_bob.id);
    let again = admin.call(Method::POST, &restore, None).await;
    problem(&again, StatusCode::NOT_FOUND);

    // Admins only.
    let (mut member, _) = world.signed_in("cy@example.com", Role::Member).await;
    let denied = member
        .call(Method::GET, "/api/v1/users/deleted", None)
        .await;
    problem(&denied, StatusCode::FORBIDDEN);
    let denied = member.call(Method::POST, &restore, None).await;
    problem(&denied, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn restoring_fails_when_the_database_does() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let bob = world.user("bob@example.com", Role::Member).await;
    admin
        .call(Method::DELETE, &format!("/api/v1/users/{}", bob.id), None)
        .await;
    world.t.db.execute_raw_for_tests(fault::DELETE_USER).await;
    let answer = admin
        .call(
            Method::POST,
            &format!("/api/v1/users/{}/restore", bob.id),
            None,
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn the_deleted_list_fails_when_the_database_does() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let bob = world.user("bob@example.com", Role::Member).await;
    admin
        .call(Method::DELETE, &format!("/api/v1/users/{}", bob.id), None)
        .await;
    world
        .t
        .db
        .execute_raw_for_tests(
            "UPDATE users SET deleted_at = 'poison' WHERE deleted_at IS NOT NULL",
        )
        .await;
    let answer = admin.call(Method::GET, "/api/v1/users/deleted", None).await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}
