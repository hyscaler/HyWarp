// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

/// A change by nobody signed in.
const CHANGE: hywarp_db::Change = hywarp_db::Change {
    at: START,
    by: None,
};

fn login_body(email: &str, password: &str) -> Option<Value> {
    Some(json!({"email": email, "password": password}))
}

#[tokio::test]
async fn health() {
    let world = World::new().await;
    let mut client = world.client();
    let answer = client.call(Method::GET, "/healthz", None).await;
    assert_eq!(
        answer.json(),
        json!({"status": "ok", "version": env!("CARGO_PKG_VERSION")})
    );
    assert_eq!(
        client.call(Method::GET, "/readyz", None).await.status,
        StatusCode::OK
    );
    assert_eq!(world.app.sweep().await, Ok(0));
    world.t.db.close().await;
    let answer = client.call(Method::GET, "/readyz", None).await;
    assert_eq!(
        problem(&answer, StatusCode::SERVICE_UNAVAILABLE)["detail"],
        "The database does not answer. Try again in a moment."
    );
}

#[tokio::test]
async fn login_logout_and_sessions() {
    let world = World::new().await;
    let ada = world.user("ada@example.com", Role::Member).await;
    let mut client = world.client();
    problem(
        &client.call(Method::GET, "/api/v1/auth/session", None).await,
        StatusCode::UNAUTHORIZED,
    );

    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", "wrong password"),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNAUTHORIZED)["detail"],
        "Wrong email or password."
    );
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("nobody@example.com", PASSWORD),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNAUTHORIZED)["detail"],
        "Wrong email or password."
    );

    let answer = client
        .call_with(
            Method::POST,
            "/api/v1/auth/login",
            login_body(" ADA@example.com ", PASSWORD),
            &[("user-agent", "tests")],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    // The answer carries this sign-in, not the one before it.
    assert_eq!(answer.json()["user"]["last_login_at"], START);
    let cookie = answer.header(header::SET_COOKIE);
    assert!(cookie.starts_with("hywarp_session="), "{cookie}");
    let max_age = hywarp_config::DEFAULT_SESSION_TTL_HOURS * 3600;
    assert!(
        cookie.contains(&format!(
            "; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}"
        )),
        "{cookie}"
    );
    assert!(!cookie.contains("Secure"));
    assert_eq!(answer.json()["user"]["email"], "ada@example.com");
    assert_eq!(
        world
            .t
            .db
            .user(ada.id)
            .await
            .unwrap()
            .unwrap()
            .last_login_at,
        Some(START)
    );

    let session = client.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(session.json()["user"]["id"], ada.id);
    assert_eq!(
        session.json()["csrf_token"].as_str(),
        client.csrf.as_deref()
    );

    // Unsafe requests need the CSRF token.
    let csrf = client.csrf.take();
    let answer = client.call(Method::POST, "/api/v1/auth/logout", None).await;
    problem(&answer, StatusCode::FORBIDDEN);
    client.csrf = Some("wrong".into());
    problem(
        &client.call(Method::POST, "/api/v1/auth/logout", None).await,
        StatusCode::FORBIDDEN,
    );
    client.csrf = csrf;

    let answer = client.call(Method::POST, "/api/v1/auth/logout", None).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    assert!(answer.header(header::SET_COOKIE).contains("Max-Age=0"));
    problem(
        &client.call(Method::GET, "/api/v1/auth/session", None).await,
        StatusCode::UNAUTHORIZED,
    );
}

#[tokio::test]
async fn sessions_end_at_their_maximum_length() {
    let world = World::with_env(&[("SESSION_MAX_DAYS", "1")]).await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    // In use all day, sliding with every request...
    for _ in 0..11 {
        world.clock.advance(2 * 3600);
        let answer = client.call(Method::GET, "/api/v1/auth/session", None).await;
        assert_eq!(answer.status, StatusCode::OK);
    }
    // ...but never past a day from the sign-in.
    world.clock.advance(2 * 3600);
    let answer = client.call(Method::GET, "/api/v1/auth/session", None).await;
    problem(&answer, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn sessions_expire_and_slide() {
    let world = World::with_env(&[("SESSION_TTL_HOURS", "2")]).await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    let hash = hywarp_auth::token_hash(client.cookies.get(cookies::SESSION).unwrap());
    // Within the first hour nothing is written.
    world.clock.advance(1800);
    assert_eq!(
        client
            .call(Method::GET, "/api/v1/auth/session", None)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        world
            .t
            .db
            .session(&hash, START)
            .await
            .unwrap()
            .unwrap()
            .expires_at,
        START + 7200
    );
    // After it, the expiry moves forward.
    world.clock.advance(3600);
    assert_eq!(
        client
            .call(Method::GET, "/api/v1/auth/session", None)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        world
            .t
            .db
            .session(&hash, START)
            .await
            .unwrap()
            .unwrap()
            .expires_at,
        world.clock.now() + 7200
    );
    world.clock.advance(7200);
    problem(
        &client.call(Method::GET, "/api/v1/auth/session", None).await,
        StatusCode::UNAUTHORIZED,
    );
    world.clock.advance(1);
    assert_eq!(world.app.sweep().await, Ok(1));
}

#[tokio::test]
async fn disabled_users_cannot_sign_in() {
    let world = World::new().await;
    let (mut client, ada) = world.signed_in("ada@example.com", Role::Member).await;
    let patch = hywarp_db::UserPatch {
        disabled: Some(true),
        ..Default::default()
    };
    world
        .t
        .db
        .update_user(ada.id, &patch, &CHANGE)
        .await
        .unwrap();
    problem(
        &client.call(Method::GET, "/api/v1/auth/session", None).await,
        StatusCode::UNAUTHORIZED,
    );
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
        )
        .await;
    problem(&answer, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logins_are_rate_limited() {
    let world = World::new().await;
    world.user("ada@example.com", Role::Member).await;
    let mut client = world.client();
    for _ in 0..5 {
        client
            .call(
                Method::POST,
                "/api/v1/auth/login",
                login_body("ada@example.com", "wrong password"),
            )
            .await;
    }
    // The account is locked for a while, even with the right password.
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
        )
        .await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);
    world.clock.advance(900);
    assert_eq!(
        client
            .call(
                Method::POST,
                "/api/v1/auth/login",
                login_body("ada@example.com", PASSWORD)
            )
            .await
            .status,
        StatusCode::OK
    );
    // One address trying many accounts.
    let mut spray = world.client();
    spray.ip = "10.9.9.9";
    for n in 0..20 {
        spray
            .call(
                Method::POST,
                "/api/v1/auth/login",
                login_body(&format!("u{n}@example.com"), "x"),
            )
            .await;
    }
    let answer = spray
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
        )
        .await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn behind_a_proxy_the_forwarded_address_counts() {
    let world = World::with_env(&[("BEHIND_PROXY", "true")]).await;
    world.user("ada@example.com", Role::Member).await;
    let mut client = world.client();
    for n in 0..20 {
        client
            .call_with(
                Method::POST,
                "/api/v1/auth/login",
                login_body(&format!("u{n}@example.com"), "x"),
                &[("x-forwarded-for", "1.1.1.1, 203.0.113.9")],
            )
            .await;
    }
    let blocked = client
        .call_with(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
            &[("x-forwarded-for", "203.0.113.9")],
        )
        .await;
    problem(&blocked, StatusCode::TOO_MANY_REQUESTS);
    let other = client
        .call_with(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
            &[("x-forwarded-for", "203.0.113.10")],
        )
        .await;
    assert_eq!(other.status, StatusCode::OK);
}

/// The TOTP code for `secret` (base32) at `now`.
pub(crate) fn code(secret: &str, now: i64) -> String {
    let secret = hywarp_auth::totp::decode_secret(secret).unwrap();
    hywarp_auth::totp::code(&secret, u64::try_from(now).unwrap() / 30)
}

#[tokio::test]
async fn two_factor_sign_in() {
    let world = World::new().await;
    let (mut client, ada) = world.signed_in("ada@example.com", Role::Member).await;
    let setup = client
        .call(Method::POST, "/api/v1/me/totp/setup", None)
        .await;
    assert_eq!(setup.status, StatusCode::OK);
    let secret = setup.json()["secret"].as_str().unwrap().to_string();
    let decoded = hywarp_auth::totp::decode_secret(&secret).unwrap();
    assert_eq!(
        setup.json()["otpauth_url"],
        hywarp_auth::totp::url(crate::APP_NAME, "ada@example.com", &decoded)
    );

    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/totp/enable",
            Some(json!({"code": "000000"})),
        )
        .await;
    // A wrong code, unless the clock happens to make it right.
    if code(&secret, START) != "000000" {
        assert_eq!(
            problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["code"],
            "That code is not correct. Try the next one."
        );
    }
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/totp/enable",
            Some(json!({"code": code(&secret, START)})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.json()["totp_enabled"], true);
    let again = client
        .call(Method::POST, "/api/v1/me/totp/setup", None)
        .await;
    problem(&again, StatusCode::CONFLICT);

    // Signing in now takes two steps.
    client.call(Method::POST, "/api/v1/auth/logout", None).await;
    let mut fresh = world.client();
    let answer = fresh
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
        )
        .await;
    assert_eq!(answer.json(), json!({"mfa_required": true}));
    assert!(answer.header(header::SET_COOKIE).contains("Max-Age=300"));
    problem(
        &fresh.call(Method::GET, "/api/v1/auth/session", None).await,
        StatusCode::UNAUTHORIZED,
    );
    // The code used to enable it cannot be used again.
    let answer = fresh
        .call(
            Method::POST,
            "/api/v1/auth/login/totp",
            Some(json!({"code": code(&secret, START)})),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNAUTHORIZED)["detail"],
        "That code is not correct. Try the next one."
    );
    world.clock.advance(30);
    let answer = fresh
        .call(
            Method::POST,
            "/api/v1/auth/login/totp",
            Some(json!({"code": code(&secret, world.clock.now())})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    assert_eq!(answer.json()["user"]["totp_enabled"], true);
    assert_eq!(answer.json()["user"]["last_login_at"], world.clock.now());
    assert_eq!(
        fresh
            .call(Method::GET, "/api/v1/auth/session", None)
            .await
            .status,
        StatusCode::OK
    );
    // A finished login is no longer waiting for a code.
    let answer = fresh
        .call(
            Method::POST,
            "/api/v1/auth/login/totp",
            Some(json!({"code": "123456"})),
        )
        .await;
    problem(&answer, StatusCode::UNAUTHORIZED);

    // Wrong codes are limited per pending login.
    let mut guesser = world.client();
    guesser
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
        )
        .await;
    for _ in 0..5 {
        guesser
            .call(
                Method::POST,
                "/api/v1/auth/login/totp",
                Some(json!({"code": "abc"})),
            )
            .await;
    }
    let answer = guesser
        .call(
            Method::POST,
            "/api/v1/auth/login/totp",
            Some(json!({"code": "abc"})),
        )
        .await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);

    // A user disabled between the steps.
    let mut late = world.client();
    late.call(
        Method::POST,
        "/api/v1/auth/login",
        login_body("ada@example.com", PASSWORD),
    )
    .await;
    let patch = hywarp_db::UserPatch {
        disabled: Some(true),
        ..Default::default()
    };
    world
        .t
        .db
        .update_user(ada.id, &patch, &CHANGE)
        .await
        .unwrap();
    problem(
        &late
            .call(
                Method::POST,
                "/api/v1/auth/login/totp",
                Some(json!({"code": "123456"})),
            )
            .await,
        StatusCode::UNAUTHORIZED,
    );
    let patch = hywarp_db::UserPatch {
        disabled: Some(false),
        ..Default::default()
    };
    world
        .t
        .db
        .update_user(ada.id, &patch, &CHANGE)
        .await
        .unwrap();

    // Turning it off needs the password.
    let answer = fresh
        .call(
            Method::POST,
            "/api/v1/me/totp/disable",
            Some(json!({"password": "wrong password"})),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["password"],
        "The password is not correct."
    );
    let answer = fresh
        .call(
            Method::POST,
            "/api/v1/me/totp/disable",
            Some(json!({"password": PASSWORD})),
        )
        .await;
    assert_eq!(answer.json()["totp_enabled"], false);
    problem(
        &world
            .client()
            .call(
                Method::POST,
                "/api/v1/auth/login/totp",
                Some(json!({"code": "1"})),
            )
            .await,
        StatusCode::UNAUTHORIZED,
    );
}

#[tokio::test]
async fn my_profile_and_password() {
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut other_session, _) = (world.client(), ());
    other_session
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
        )
        .await;

    let answer = client
        .call(Method::PATCH, "/api/v1/me", Some(json!({"name": "  "})))
        .await;
    problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    let answer = client
        .call(
            Method::PATCH,
            "/api/v1/me",
            Some(json!({"name": " Ada L "})),
        )
        .await;
    assert_eq!(answer.json()["name"], "Ada L");

    let change =
        |current: &str, new: &str| Some(json!({"current_password": current, "new_password": new}));
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/password",
            change(PASSWORD, "short"),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["new_password"],
        "Use at least 12 characters."
    );
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/password",
            change("wrong password", "a new long password"),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["current_password"],
        "The current password is not correct."
    );
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/password",
            change(PASSWORD, "a new long password"),
        )
        .await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    // This session stays, the other ends.
    assert_eq!(
        client
            .call(Method::GET, "/api/v1/auth/session", None)
            .await
            .status,
        StatusCode::OK
    );
    problem(
        &other_session
            .call(Method::GET, "/api/v1/auth/session", None)
            .await,
        StatusCode::UNAUTHORIZED,
    );
    let answer = world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", "a new long password"),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
}

#[tokio::test]
async fn users_are_for_admins() {
    let world = World::new().await;
    let (mut admin, me) = world.signed_in("admin@example.com", Role::Admin).await;
    let (mut member, bob) = world.signed_in("bob@example.com", Role::Member).await;

    let answer = member.call(Method::GET, "/api/v1/users", None).await;
    assert_eq!(
        problem(&answer, StatusCode::FORBIDDEN)["detail"],
        "Only admins can do that."
    );

    let list = admin
        .call(Method::GET, "/api/v1/users?page=2&per_page=1", None)
        .await;
    assert_eq!(list.json()["total"], 2);
    assert_eq!(list.json()["page"], 2);
    assert_eq!(list.json()["items"][0]["id"], bob.id);
    let list = admin
        .call(Method::GET, "/api/v1/users?per_page=1000&page=0", None)
        .await;
    assert_eq!(
        (list.json()["per_page"].clone(), list.json()["page"].clone()),
        (json!(100), json!(1))
    );

    let bad = json!({"email": "x", "name": "", "role": "root", "password": "short"});
    let answer = admin.call(Method::POST, "/api/v1/users", Some(bad)).await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]
            .as_object()
            .map(|o| o.len()),
        Some(4)
    );
    let carol = json!({"email": "Carol@example.com", "name": "Carol", "role": "member", "password": PASSWORD});
    let answer = admin
        .call(Method::POST, "/api/v1/users", Some(carol.clone()))
        .await;
    assert_eq!(answer.status, StatusCode::CREATED);
    let carol_id = answer.json()["id"].as_i64().unwrap();
    assert_eq!(answer.json()["email"], "carol@example.com");
    problem(
        &admin.call(Method::POST, "/api/v1/users", Some(carol)).await,
        StatusCode::CONFLICT,
    );

    let path = format!("/api/v1/users/{}", bob.id);
    let answer = admin
        .call(Method::PATCH, &path, Some(json!({"name": "", "role": "x"})))
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]
            .as_object()
            .map(|o| o.len()),
        Some(2)
    );
    let answer = admin
        .call(
            Method::PATCH,
            &path,
            Some(json!({"name": "Robert", "role": "admin"})),
        )
        .await;
    assert_eq!(
        (answer.json()["name"].clone(), answer.json()["role"].clone()),
        (json!("Robert"), json!("admin"))
    );
    // Disabling ends their sessions.
    let answer = admin
        .call(Method::PATCH, &path, Some(json!({"disabled": true})))
        .await;
    assert_eq!(answer.json()["disabled"], true);
    problem(
        &member.call(Method::GET, "/api/v1/auth/session", None).await,
        StatusCode::UNAUTHORIZED,
    );

    let mine = format!("/api/v1/users/{}", me.id);
    for body in [json!({"role": "member"}), json!({"disabled": true})] {
        let answer = admin.call(Method::PATCH, &mine, Some(body)).await;
        assert_eq!(
            problem(&answer, StatusCode::CONFLICT)["detail"],
            "You cannot demote or disable yourself."
        );
    }
    assert_eq!(
        admin
            .call(Method::PATCH, &mine, Some(json!({"name": "Me"})))
            .await
            .status,
        StatusCode::OK
    );
    problem(
        &admin
            .call(Method::PATCH, "/api/v1/users/9999", Some(json!({})))
            .await,
        StatusCode::NOT_FOUND,
    );

    problem(
        &admin.call(Method::DELETE, &mine, None).await,
        StatusCode::CONFLICT,
    );
    let carol_path = format!("/api/v1/users/{carol_id}");
    assert_eq!(
        admin.call(Method::DELETE, &carol_path, None).await.status,
        StatusCode::NO_CONTENT
    );
    problem(
        &admin.call(Method::DELETE, &carol_path, None).await,
        StatusCode::NOT_FOUND,
    );
}

#[tokio::test]
async fn database_failures_are_500s_without_details() {
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Admin).await;
    world.t.db.close().await;
    let answer = client.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(
        problem(&answer, StatusCode::INTERNAL_SERVER_ERROR)["detail"],
        "Something went wrong on our side."
    );
    let answer = world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn bad_requests() {
    let world = World::new().await;
    let mut client = world.client();
    let answer = client
        .call_with(
            Method::POST,
            "/api/v1/auth/login",
            None,
            &[("content-type", "application/json")],
        )
        .await;
    problem(&answer, StatusCode::BAD_REQUEST);
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            Some(json!({"email": 1})),
        )
        .await;
    problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    problem(
        &client.call(Method::GET, "/api/v1/nothing", None).await,
        StatusCode::NOT_FOUND,
    );
    problem(
        &client.call(Method::GET, "/api/v2/anything", None).await,
        StatusCode::NOT_FOUND,
    );
    let huge = json!({"email": "a".repeat(BODY_LIMIT), "password": "x"});
    let answer = client
        .call(Method::POST, "/api/v1/auth/login", Some(huge))
        .await;
    problem(&answer, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn security_headers_everywhere() {
    let world = World::new().await;
    let mut client = world.client();
    for path in ["/", "/api/v1/auth/session", "/healthz"] {
        let answer = client.call(Method::GET, path, None).await;
        assert!(
            answer
                .header(header::CONTENT_SECURITY_POLICY)
                .contains("script-src 'self'"),
            "{path}"
        );
        assert_eq!(answer.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        assert_eq!(answer.header(header::X_FRAME_OPTIONS), "DENY");
        assert_eq!(answer.header(header::STRICT_TRANSPORT_SECURITY), "");
    }
    let api = client.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(api.header(header::CACHE_CONTROL), "no-store");

    // A handler may set its own Content Security Policy and Referrer
    // Policy, but nothing weaker for the rest.
    let loose = || async {
        (
            [
                (header::CONTENT_SECURITY_POLICY, "default-src 'none'"),
                (header::REFERRER_POLICY, "no-referrer"),
                (header::X_CONTENT_TYPE_OPTIONS, "sniff"),
                (header::X_FRAME_OPTIONS, "ALLOWALL"),
                (header::CACHE_CONTROL, "public, max-age=3600"),
                (
                    header::HeaderName::from_static("permissions-policy"),
                    "camera=*",
                ),
                (
                    header::HeaderName::from_static("cross-origin-opener-policy"),
                    "unsafe-none",
                ),
            ],
            "x",
        )
    };
    let router = axum::Router::new()
        .route("/api/loose", axum::routing::get(loose))
        .route("/loose", axum::routing::get(loose))
        .layer(axum::middleware::from_fn_with_state(
            world.app.clone(),
            security_headers,
        ));
    let mut client = Client::new(router);
    for path in ["/api/loose", "/loose"] {
        let answer = client.call(Method::GET, path, None).await;
        assert_eq!(
            answer.header(header::CONTENT_SECURITY_POLICY),
            "default-src 'none'"
        );
        assert_eq!(answer.header(header::REFERRER_POLICY), "no-referrer");
        assert_eq!(answer.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        assert_eq!(answer.header(header::X_FRAME_OPTIONS), "DENY");
        assert_eq!(
            answer.header(header::HeaderName::from_static("permissions-policy")),
            "camera=(), microphone=(), geolocation=(), payment=()"
        );
        assert_eq!(
            answer.header(header::HeaderName::from_static(
                "cross-origin-opener-policy"
            )),
            "same-origin"
        );
    }
    // Only the API's caching is forced; the rest keep their own.
    let answer = client.call(Method::GET, "/api/loose", None).await;
    assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
    let answer = client.call(Method::GET, "/loose", None).await;
    assert_eq!(answer.header(header::CACHE_CONTROL), "public, max-age=3600");

    let https = World::with_env(&[("PUBLIC_URL", "https://app.example.com")]).await;
    let (_, _) = https.signed_in("ada@example.com", Role::Member).await;
    let mut client = https.client();
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            login_body("ada@example.com", PASSWORD),
        )
        .await;
    assert!(answer.header(header::SET_COOKIE).ends_with("; Secure"));
    assert_eq!(
        answer.header(header::STRICT_TRANSPORT_SECURITY),
        "max-age=31536000; includeSubDomains"
    );
}

#[tokio::test]
async fn the_frontend() {
    let world = World::new().await;
    let mut client = world.client();
    let index = hywarp_web::index();
    for path in ["/", "/users", "/installation/step-1"] {
        let answer = client.call(Method::GET, path, None).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}");
        assert_eq!(answer.header(header::ETAG), index.etag);
        assert_eq!(answer.header(header::CACHE_CONTROL), "no-cache");
        assert_eq!(
            answer.header(header::CONTENT_TYPE),
            "text/html; charset=utf-8"
        );
    }
    let answer = client.call(Method::GET, "/missing.js", None).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    let answer = client
        .call_with(Method::GET, "/", None, &[("if-none-match", index.etag)])
        .await;
    assert_eq!(answer.status, StatusCode::NOT_MODIFIED);
    assert!(answer.bytes.is_empty());
    let answer = client
        .call_with(
            Method::GET,
            "/",
            None,
            &[("if-none-match", "\"other\", \"x\"")],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(
        client.call(Method::HEAD, "/", None).await.status,
        StatusCode::OK
    );

    for asset in hywarp_web::ASSETS {
        let path = format!("/{}", asset.path);
        let plain = client.call(Method::GET, &path, None).await;
        assert_eq!(plain.bytes, asset.bytes, "{path}");
        assert_eq!(plain.header(header::CONTENT_ENCODING), "");
        let expected = if asset.immutable() {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        assert_eq!(plain.header(header::CACHE_CONTROL), expected);
        let zipped = client
            .call_with(
                Method::GET,
                &path,
                None,
                &[("accept-encoding", "br, gzip;q=0.8")],
            )
            .await;
        match asset.gzip {
            Some(gz) => {
                assert_eq!(zipped.header(header::CONTENT_ENCODING), "gzip");
                assert_eq!(zipped.bytes, gz);
            }
            None => assert_eq!(zipped.bytes, asset.bytes),
        }
    }
}
