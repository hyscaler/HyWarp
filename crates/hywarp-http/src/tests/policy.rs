// SPDX-License-Identifier: AGPL-3.0-or-later

//! The project's two-factor policy (`TOTP_POLICY`).

use super::api::code;
use super::*;

/// Turns on TOTP for the signed-in `client`.
async fn enable_totp(client: &mut Client, now: i64) {
    let setup = client
        .call(Method::POST, "/api/v1/me/totp/setup", None)
        .await;
    assert_eq!(setup.status, StatusCode::OK, "{:?}", setup.json());
    let secret = setup.json()["secret"].as_str().unwrap().to_string();
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/totp/enable",
            Some(json!({"code": code(&secret, now)})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
}

#[tokio::test]
async fn optional_requires_nothing() {
    let world = World::with_policy(TotpPolicy::Optional).await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let session = client.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(session.json()["totp_required"], false);
    let users = client.call(Method::GET, "/api/v1/users", None).await;
    assert_eq!(users.status, StatusCode::OK);
}

#[tokio::test]
async fn admins_must_turn_it_on_first() {
    let world = World::with_policy(TotpPolicy::Admins).await;
    // Members are not covered.
    let (mut member, _) = world.signed_in("bob@example.com", Role::Member).await;
    let session = member.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(session.json()["totp_required"], false);
    let me = member
        .call(Method::PATCH, "/api/v1/me", Some(json!({"name": "Bob"})))
        .await;
    assert_eq!(me.status, StatusCode::OK);

    // An admin reaches only the session, sign-out and TOTP setup.
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let session = admin.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(session.json()["totp_required"], true);
    let users = admin.call(Method::GET, "/api/v1/users", None).await;
    assert_eq!(
        problem(&users, StatusCode::FORBIDDEN)["detail"],
        "Turn on two-factor sign-in to continue."
    );
    enable_totp(&mut admin, START).await;
    let users = admin.call(Method::GET, "/api/v1/users", None).await;
    assert_eq!(users.status, StatusCode::OK);
    let session = admin.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(session.json()["totp_required"], false);

    // Once on, it stays on.
    let off = admin
        .call(
            Method::POST,
            "/api/v1/me/totp/disable",
            Some(json!({"password": PASSWORD})),
        )
        .await;
    assert_eq!(
        problem(&off, StatusCode::FORBIDDEN)["detail"],
        "Two-factor sign-in is required for your account."
    );
    let out = admin.call(Method::POST, "/api/v1/auth/logout", None).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn everyone_must_turn_it_on() {
    let world = World::with_policy(TotpPolicy::Everyone).await;
    let (mut member, _) = world.signed_in("bob@example.com", Role::Member).await;
    let session = member.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(session.json()["totp_required"], true);
    let me = member
        .call(Method::PATCH, "/api/v1/me", Some(json!({"name": "Bob"})))
        .await;
    problem(&me, StatusCode::FORBIDDEN);
    enable_totp(&mut member, START).await;
    let me = member
        .call(Method::PATCH, "/api/v1/me", Some(json!({"name": "Bob"})))
        .await;
    assert_eq!(me.status, StatusCode::OK);
}

#[test]
fn who_is_covered() {
    let user = |role, totp_enabled| hywarp_db::User {
        id: 1,
        email: "a@example.com".into(),
        name: "A".into(),
        role,
        totp_enabled,
        disabled: false,
        created_at: 0,
        updated_at: 0,
        created_by: None,
        updated_by: None,
        email_verified_at: None,
        last_login_at: None,
    };
    for (policy, role, covered) in [
        (TotpPolicy::Optional, Role::Admin, false),
        (TotpPolicy::Admins, Role::Admin, true),
        (TotpPolicy::Admins, Role::Member, false),
        (TotpPolicy::Everyone, Role::Member, true),
    ] {
        assert_eq!(policy.covers(&user(role, false)), covered, "{policy:?}");
        assert_eq!(policy.requires(&user(role, false)), covered, "{policy:?}");
        assert!(!policy.requires(&user(role, true)), "{policy:?}");
    }
    assert_eq!(Runtime::system().totp_policy, TOTP_POLICY);
}
