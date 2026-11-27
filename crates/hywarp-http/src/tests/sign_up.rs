// SPDX-License-Identifier: AGPL-3.0-or-later

//! `POST /api/v1/auth/sign-up`.

use super::*;

fn body(email: &str) -> Option<Value> {
    Some(json!({"name": " Bob ", "email": email, "password": PASSWORD}))
}

#[tokio::test]
async fn visitors_sign_up_as_members() {
    let world = World::new().await;
    let mut client = world.client();
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            body(" Bob@Example.com "),
        )
        .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    let json = answer.json();
    assert_eq!(json["user"]["email"], "bob@example.com");
    assert_eq!(json["user"]["name"], "Bob");
    assert_eq!(json["user"]["role"], "member");
    assert_eq!(json["user"]["last_login_at"], START);
    assert_eq!(json["totp_required"], false);
    // Signed in straight away.
    let session = client.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(session.status, StatusCode::OK);

    // The same email again.
    let again = world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            body("bob@example.com"),
        )
        .await;
    assert_eq!(
        problem(&again, StatusCode::CONFLICT)["detail"],
        "That email already has an account. Sign in instead."
    );
}

#[tokio::test]
async fn sign_ups_are_checked_and_limited() {
    let world = World::new().await;
    let mut client = world.client();
    let bad = client
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            Some(json!({"name": "", "email": "nope", "password": "short"})),
        )
        .await;
    let errors = &problem(&bad, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    for field in ["name", "email", "password"] {
        assert!(errors[field].is_string(), "{field}: {errors}");
    }
    // Five tries per address in the window, whatever their outcome.
    for n in 1..5 {
        let email = format!("user{n}@example.com");
        let answer = client
            .call(Method::POST, "/api/v1/auth/sign-up", body(&email))
            .await;
        assert_eq!(answer.status, StatusCode::CREATED);
    }
    let refused = client
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            body("late@example.com"),
        )
        .await;
    problem(&refused, StatusCode::TOO_MANY_REQUESTS);
    world.clock.advance(limiter::WINDOW);
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            body("late@example.com"),
        )
        .await;
    assert_eq!(answer.status, StatusCode::CREATED);
}

#[tokio::test]
async fn sign_up_failures() {
    let world = World::new().await;
    // No randomness for the password salt.
    world.clock.break_randomness();
    let answer = world
        .client()
        .call(Method::POST, "/api/v1/auth/sign-up", body("a@example.com"))
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn sign_up_needs_two_factor_when_the_policy_says_so() {
    let world = World::with_policy(TotpPolicy::Everyone).await;
    let answer = world
        .client()
        .call(Method::POST, "/api/v1/auth/sign-up", body("a@example.com"))
        .await;
    assert_eq!(answer.json()["totp_required"], true);
}

#[tokio::test]
async fn sign_ups_failing_mid_way() {
    use super::faults::fault;
    for (n, trigger) in [
        fault::INSERT_USER,
        fault::INSERT_SESSION,
        fault::RECORD_LOGIN,
    ]
    .into_iter()
    .enumerate()
    {
        let world = World::new().await;
        world.t.db.execute_raw_for_tests(trigger).await;
        let answer = world
            .client()
            .call(
                Method::POST,
                "/api/v1/auth/sign-up",
                body(&format!("u{n}@example.com")),
            )
            .await;
        problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    }
}

#[tokio::test]
async fn no_sign_up_before_setup() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::setup(
        dir.path().into(),
        HashMap::new(),
        "secret".into(),
        Runtime::system(),
    );
    let answer = Client::new(router(app))
        .call(Method::POST, "/api/v1/auth/sign-up", body("a@example.com"))
        .await;
    problem(&answer, StatusCode::SERVICE_UNAVAILABLE);
}
