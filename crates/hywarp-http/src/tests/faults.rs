// SPDX-License-Identifier: AGPL-3.0-or-later

//! Failures in the middle of a request. SQLite triggers make one kind of
//! statement fail while everything before it succeeds, so each error path
//! runs for real, without test hooks in the shipped code.

use super::*;

/// Statements that make one kind of write, or one read, fail from then on.
pub(crate) mod fault {
    pub const INSERT_EVENT: &str =
        "CREATE TRIGGER f BEFORE INSERT ON audit_events BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const INSERT_SESSION: &str =
        "CREATE TRIGGER f BEFORE INSERT ON sessions BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const UPDATE_SESSION: &str =
        "CREATE TRIGGER f BEFORE UPDATE ON sessions BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const DELETE_SESSION: &str =
        "CREATE TRIGGER f BEFORE DELETE ON sessions BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const RECORD_LOGIN: &str = "CREATE TRIGGER f BEFORE UPDATE OF last_login_at ON users BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const USE_TOTP_STEP: &str = "CREATE TRIGGER f BEFORE UPDATE OF totp_last_step ON users \
         WHEN NEW.totp_last_step IS NOT NULL BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const SET_TOTP: &str = "CREATE TRIGGER f BEFORE UPDATE OF totp_secret ON users BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const UPDATE_NAME: &str =
        "CREATE TRIGGER f BEFORE UPDATE OF name ON users BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const SET_PASSWORD: &str = "CREATE TRIGGER f BEFORE UPDATE OF password_hash ON users BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const INSERT_USER: &str =
        "CREATE TRIGGER f BEFORE INSERT ON users BEGIN SELECT RAISE(ABORT, 'fault'); END";
    pub const DELETE_USER: &str = "CREATE TRIGGER f BEFORE UPDATE OF deleted_at ON users \
        BEGIN SELECT RAISE(ABORT, 'fault'); END";
    /// Text where an integer belongs: reading credentials fails, reading
    /// the user does not.
    pub const POISON_CREDENTIALS: &str = "UPDATE users SET totp_last_step = 'poison'";
    /// Reading any user fails.
    pub const POISON_USERS: &str = "UPDATE users SET created_at = 'poison'";
    /// A stored TOTP secret that is not base32.
    pub const BAD_SECRET: &str = "UPDATE users SET totp_secret = '!!'";
}

fn login_body() -> Option<Value> {
    Some(json!({"email": "ada@example.com", "password": PASSWORD}))
}

#[tokio::test]
async fn no_randomness() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    world.clock.break_randomness();
    let calls: [(Method, &str, Option<Value>); 4] = [
        (Method::POST, "/api/v1/auth/login", login_body()),
        (Method::POST, "/api/v1/me/totp/setup", None),
        (
            Method::POST,
            "/api/v1/me/password",
            Some(json!({"current_password": PASSWORD, "new_password": "another long password"})),
        ),
        (
            Method::POST,
            "/api/v1/users",
            Some(
                json!({"email": "b@example.com", "name": "B", "role": "member", "password": PASSWORD}),
            ),
        ),
    ];
    for (method, path, body) in calls {
        problem(
            &admin.call(method, path, body).await,
            StatusCode::INTERNAL_SERVER_ERROR,
        );
    }
    let home = tempfile::tempdir().unwrap();
    let (clock, runtime) = TestClock::new();
    clock.break_randomness();
    let app = App::setup(home.path().into(), HashMap::new(), "s".into(), runtime);
    let mut client = Client::new(router(app));
    let answer = client
        .call(
            Method::POST,
            "/api/v1/setup/unlock",
            Some(json!({"secret": "s"})),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

/// Signs in as an admin, applies `fault`, makes the call and expects a 500.
async fn fails_after(fault: &'static str, method: Method, path: &str, body: Option<Value>) {
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Admin).await;
    world.t.db.execute_raw_for_tests(fault).await;
    let answer = client.call(method, path, body).await;
    assert_eq!(
        answer.status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "{fault} {path}: {:?}",
        answer.json()
    );
}

fn password_change() -> Option<Value> {
    Some(json!({"current_password": PASSWORD, "new_password": "another long password"}))
}

#[tokio::test]
async fn writes_failing_mid_request() {
    let cases: Vec<(&'static str, Method, String, Option<Value>)> = vec![
        (
            fault::DELETE_SESSION,
            Method::POST,
            "/api/v1/auth/logout".into(),
            None,
        ),
        (
            fault::UPDATE_NAME,
            Method::PATCH,
            "/api/v1/me".into(),
            Some(json!({"name": "New"})),
        ),
        (
            fault::SET_PASSWORD,
            Method::POST,
            "/api/v1/me/password".into(),
            password_change(),
        ),
        (
            fault::SET_TOTP,
            Method::POST,
            "/api/v1/me/totp/setup".into(),
            None,
        ),
        (
            fault::SET_TOTP,
            Method::POST,
            "/api/v1/me/totp/disable".into(),
            Some(json!({"password": PASSWORD})),
        ),
        (
            fault::POISON_CREDENTIALS,
            Method::POST,
            "/api/v1/me/password".into(),
            password_change(),
        ),
        (
            fault::POISON_CREDENTIALS,
            Method::POST,
            "/api/v1/me/totp/enable".into(),
            Some(json!({"code": "1"})),
        ),
        (
            fault::POISON_CREDENTIALS,
            Method::POST,
            "/api/v1/me/totp/disable".into(),
            Some(json!({"password": PASSWORD})),
        ),
        (
            fault::POISON_USERS,
            Method::GET,
            "/api/v1/auth/session".into(),
            None,
        ),
        (
            fault::INSERT_USER,
            Method::POST,
            "/api/v1/users".into(),
            Some(
                json!({"email": "b@example.com", "name": "B", "role": "member", "password": PASSWORD}),
            ),
        ),
        (
            fault::UPDATE_NAME,
            Method::PATCH,
            "/api/v1/users/1".into(),
            Some(json!({"name": "X"})),
        ),
    ];
    for (fault, method, path, body) in cases {
        fails_after(fault, method, &path, body).await;
    }
}

#[tokio::test]
async fn admin_reads_failing() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    // Another user that cannot be read; the admin still can be.
    let bob = world.user("bob@example.com", Role::Member).await;
    world
        .t
        .db
        .execute_raw_for_tests(
            "UPDATE users SET created_at = 'poison' WHERE email = 'bob@example.com'",
        )
        .await;
    problem(
        &admin.call(Method::GET, "/api/v1/users", None).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
    let _ = bob;
}

#[tokio::test]
async fn disabling_a_user_whose_sessions_cannot_end() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let (_, bob) = world.signed_in("bob@example.com", Role::Member).await;
    world
        .t
        .db
        .execute_raw_for_tests(fault::DELETE_SESSION)
        .await;
    let path = format!("/api/v1/users/{}", bob.id);
    let answer = admin
        .call(Method::PATCH, &path, Some(json!({"disabled": true})))
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn deleting_a_user_that_cannot_be_deleted() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("ada@example.com", Role::Admin).await;
    let bob = world.user("bob@example.com", Role::Member).await;
    world.t.db.execute_raw_for_tests(fault::DELETE_USER).await;
    let path = format!("/api/v1/users/{}", bob.id);
    problem(
        &admin.call(Method::DELETE, &path, None).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
}

#[tokio::test]
async fn enabling_totp_when_the_step_cannot_be_saved() {
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    let setup = client
        .call(Method::POST, "/api/v1/me/totp/setup", None)
        .await;
    let secret =
        hywarp_auth::totp::decode_secret(setup.json()["secret"].as_str().unwrap()).unwrap();
    let code = hywarp_auth::totp::code(&secret, u64::try_from(START).unwrap() / 30);
    world.t.db.execute_raw_for_tests(fault::USE_TOTP_STEP).await;
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/totp/enable",
            Some(json!({"code": code})),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    // And when enabling itself cannot be saved.
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    let setup = client
        .call(Method::POST, "/api/v1/me/totp/setup", None)
        .await;
    let secret =
        hywarp_auth::totp::decode_secret(setup.json()["secret"].as_str().unwrap()).unwrap();
    let code = hywarp_auth::totp::code(&secret, u64::try_from(START).unwrap() / 30);
    world.t.db.execute_raw_for_tests(fault::SET_TOTP).await;
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/totp/enable",
            Some(json!({"code": code})),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn unusable_totp_secrets_and_clocks() {
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    world.t.db.execute_raw_for_tests(fault::BAD_SECRET).await;
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/totp/enable",
            Some(json!({"code": "123456"})),
        )
        .await;
    problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    // A clock before 1970 matches no code.
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    client
        .call(Method::POST, "/api/v1/me/totp/setup", None)
        .await;
    world.clock.advance(-2 * START);
    world
        .t
        .db
        .execute_raw_for_tests("UPDATE sessions SET expires_at = -1")
        .await;
    let answer = client
        .call(
            Method::POST,
            "/api/v1/me/totp/enable",
            Some(json!({"code": "123456"})),
        )
        .await;
    problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn logins_failing_mid_way() {
    for fault in [fault::INSERT_SESSION, fault::RECORD_LOGIN] {
        let world = World::new().await;
        world.user("ada@example.com", Role::Member).await;
        world.t.db.execute_raw_for_tests(fault).await;
        let answer = world
            .client()
            .call(Method::POST, "/api/v1/auth/login", login_body())
            .await;
        problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    }
}

/// A user with TOTP on, a client past the password step, and the secret.
async fn half_signed_in() -> (World, Client, Vec<u8>) {
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    let setup = client
        .call(Method::POST, "/api/v1/me/totp/setup", None)
        .await;
    let secret =
        hywarp_auth::totp::decode_secret(setup.json()["secret"].as_str().unwrap()).unwrap();
    let code = hywarp_auth::totp::code(&secret, u64::try_from(START).unwrap() / 30);
    client
        .call(
            Method::POST,
            "/api/v1/me/totp/enable",
            Some(json!({"code": code})),
        )
        .await;
    world.clock.advance(30);
    let mut fresh = world.client();
    let answer = fresh
        .call(Method::POST, "/api/v1/auth/login", login_body())
        .await;
    assert_eq!(answer.json(), json!({"mfa_required": true}));
    (world, fresh, secret)
}

#[tokio::test]
async fn totp_logins_failing_mid_way() {
    for fault in [
        fault::USE_TOTP_STEP,
        fault::UPDATE_SESSION,
        fault::RECORD_LOGIN,
        fault::POISON_CREDENTIALS,
    ] {
        let (world, mut client, secret) = half_signed_in().await;
        world.t.db.execute_raw_for_tests(fault).await;
        let code = hywarp_auth::totp::code(&secret, u64::try_from(world.clock.now()).unwrap() / 30);
        let answer = client
            .call(
                Method::POST,
                "/api/v1/auth/login/totp",
                Some(json!({"code": code})),
            )
            .await;
        assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR, "{fault}");
    }
    let (world, mut client, _) = half_signed_in().await;
    world.t.db.close().await;
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/login/totp",
            Some(json!({"code": "123456"})),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn sliding_expiry_that_cannot_be_saved() {
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    world.clock.advance(7200);
    world
        .t
        .db
        .execute_raw_for_tests(fault::UPDATE_SESSION)
        .await;
    problem(
        &client.call(Method::GET, "/api/v1/auth/session", None).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
}

#[tokio::test]
async fn setup_mode_refuses_logins_and_admin_routes() {
    let home = tempfile::tempdir().unwrap();
    let (_clock, runtime) = TestClock::new();
    let app = App::setup(home.path().into(), HashMap::new(), "s".into(), runtime);
    let mut client = Client::new(router(app));
    for (method, path) in [
        (Method::POST, "/api/v1/auth/login"),
        (Method::POST, "/api/v1/auth/login/totp"),
        (Method::GET, "/api/v1/users"),
    ] {
        let body =
            (method == Method::POST).then(|| json!({"email": "a", "password": "b", "code": "1"}));
        problem(
            &client.call(method, path, body).await,
            StatusCode::SERVICE_UNAVAILABLE,
        );
    }
}

#[tokio::test]
async fn other_sessions_that_cannot_end_after_a_password_change() {
    let world = World::new().await;
    let (mut client, _) = world.signed_in("ada@example.com", Role::Member).await;
    world
        .client()
        .call(Method::POST, "/api/v1/auth/login", login_body())
        .await;
    world
        .t
        .db
        .execute_raw_for_tests(fault::DELETE_SESSION)
        .await;
    let answer = client
        .call(Method::POST, "/api/v1/me/password", password_change())
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}
