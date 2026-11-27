// SPDX-License-Identifier: AGPL-3.0-or-later

//! Every version of a user (ADR 0009).

use super::*;

#[tokio::test]
async fn admins_see_every_version() {
    let world = World::new().await;
    let (mut admin, ada) = world.signed_in("ada@example.com", Role::Admin).await;
    let bob = world.user("bob@example.com", Role::Member).await;
    let path = format!("/api/v1/users/{}", bob.id);
    admin
        .call(Method::PATCH, &path, Some(json!({"name": "Robert"})))
        .await;
    let history = admin
        .call(Method::GET, &format!("{path}/history"), None)
        .await;
    assert_eq!(history.status, StatusCode::OK);
    let items = history.json()["items"].clone();
    assert_eq!(items[0]["version"], 1);
    assert_eq!(items[0]["change"], "created");
    assert_eq!(items[0]["name"], "Test User");
    assert_eq!(items[1]["change"], "updated");
    assert_eq!(items[1]["name"], "Robert");
    assert_eq!(items[1]["changed_by"], ada.id);
    assert_eq!(items[1]["totp_enabled"], false);
    assert_eq!(items[1]["disabled"], false);

    let missing = admin
        .call(Method::GET, "/api/v1/users/9999/history", None)
        .await;
    problem(&missing, StatusCode::NOT_FOUND);
    let (mut member, _) = world.signed_in("cy@example.com", Role::Member).await;
    let denied = member
        .call(Method::GET, &format!("{path}/history"), None)
        .await;
    problem(&denied, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn history_fails_when_the_database_does() {
    let world = World::new().await;
    let (mut admin, ada) = world.signed_in("ada@example.com", Role::Admin).await;
    world
        .t
        .db
        .execute_raw_for_tests("DROP TABLE users_history")
        .await;
    let answer = admin
        .call(
            Method::GET,
            &format!("/api/v1/users/{}/history", ada.id),
            None,
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}
