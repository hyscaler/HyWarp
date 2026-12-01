// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const SECRET: &str = "open-sesame";

fn setup_app(home: &std::path::Path) -> (App, TestClock) {
    let (clock, source) = TestClock::new();
    let app = App::setup(home.to_path_buf(), HashMap::new(), SECRET.into(), source);
    (app, clock)
}

async fn unlocked(app: &App) -> Client {
    let mut client = Client::new(router(app.clone()));
    let answer = client
        .call(
            Method::POST,
            "/api/v1/setup/unlock",
            Some(json!({"secret": SECRET})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(
        answer
            .header(header::SET_COOKIE)
            .contains("Path=/api/v1/setup; HttpOnly; SameSite=Strict")
    );
    client
}

fn server_step() -> Value {
    json!({"public_url": "http://127.0.0.1:8080", "bind_host": "127.0.0.1", "port": 8080, "behind_proxy": false})
}

fn admin_step() -> Value {
    json!({"name": "Ada", "email": "ada@example.com", "password": PASSWORD})
}

#[tokio::test]
async fn the_whole_wizard() {
    let home = tempfile::tempdir().unwrap();
    let (app, _clock) = setup_app(home.path());
    let mut installed = app.installed();
    let mut client = Client::new(router(app.clone()));

    let status = client.call(Method::GET, "/api/v1/setup/status", None).await;
    assert_eq!(status.json(), json!({"setup_required": true}));
    // Everything else waits for setup.
    let answer = client.call(Method::GET, "/api/v1/auth/session", None).await;
    problem(&answer, StatusCode::SERVICE_UNAVAILABLE);
    problem(
        &client.call(Method::GET, "/readyz", None).await,
        StatusCode::SERVICE_UNAVAILABLE,
    );
    let report = json!({"t": "AAAAAAAAAAAAAAAAAAAAAA", "w": 800, "h": 600});
    let answer = client
        .call(Method::POST, "/api/v1/visits/screen", Some(report))
        .await;
    problem(&answer, StatusCode::SERVICE_UNAVAILABLE);
    assert!(app.sweep().await.is_err());
    assert!(app.sweep_visits().await.is_err());
    // Steps need the secret first.
    for (path, body) in [
        ("/api/v1/setup/server", server_step()),
        (
            "/api/v1/setup/database",
            json!({"kind": "sqlite", "path": "x.db"}),
        ),
        ("/api/v1/setup/admin", admin_step()),
        ("/api/v1/setup/install", json!({})),
    ] {
        problem(
            &client.call(Method::POST, path, Some(body)).await,
            StatusCode::UNAUTHORIZED,
        );
    }
    client
        .cookies
        .insert(cookies::SETUP.into(), "forged".into());
    let answer = client
        .call(Method::POST, "/api/v1/setup/server", Some(server_step()))
        .await;
    problem(&answer, StatusCode::UNAUTHORIZED);
    let answer = client
        .call(
            Method::POST,
            "/api/v1/setup/unlock",
            Some(json!({"secret": "wrong"})),
        )
        .await;
    let json = problem(&answer, StatusCode::UNAUTHORIZED);
    assert_eq!(json["detail"], "That access secret is not right.");

    let mut client = unlocked(&app).await;
    // Without the CSRF token.
    let csrf = client.csrf.take();
    let answer = client
        .call(Method::POST, "/api/v1/setup/server", Some(server_step()))
        .await;
    problem(&answer, StatusCode::FORBIDDEN);
    client.csrf = csrf;

    let answer = client.call(Method::GET, "/api/v1/setup/review", None).await;
    problem(&answer, StatusCode::CONFLICT);
    let answer = client
        .call(Method::POST, "/api/v1/setup/install", Some(json!({})))
        .await;
    problem(&answer, StatusCode::CONFLICT);

    let bad = json!({"public_url": "nope", "bind_host": "x", "port": 0, "behind_proxy": false});
    let answer = client
        .call(Method::POST, "/api/v1/setup/server", Some(bad))
        .await;
    let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["errors"]["port"], "Use a port between 1 and 65535.");
    assert_eq!(
        client
            .call(Method::POST, "/api/v1/setup/server", Some(server_step()))
            .await
            .status,
        StatusCode::NO_CONTENT
    );

    let answer = client
        .call(
            Method::POST,
            "/api/v1/setup/database",
            Some(json!({"kind": "sqlite", "path": ""})),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]["path"],
        "Enter a file path."
    );
    let answer = client
        .call(
            Method::POST,
            "/api/v1/setup/database",
            Some(json!({"kind": "postgres", "url": "sqlite://x"})),
        )
        .await;
    problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    let answer = client
        .call(
            Method::POST,
            "/api/v1/setup/database",
            Some(json!({"kind": "sqlite", "path": "data/app.db"})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);

    let answer = client
        .call(
            Method::POST,
            "/api/v1/setup/admin",
            Some(json!({"name": "", "email": "x", "password": "y"})),
        )
        .await;
    assert_eq!(
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"]
            .as_object()
            .map(|o| o.len()),
        Some(3)
    );
    assert_eq!(
        client
            .call(Method::POST, "/api/v1/setup/admin", Some(admin_step()))
            .await
            .status,
        StatusCode::NO_CONTENT
    );

    let review = client.call(Method::GET, "/api/v1/setup/review", None).await;
    assert_eq!(review.status, StatusCode::OK);
    assert_eq!(review.json()["admin_email"], "ada@example.com");
    assert_eq!(review.json()["port"], 8080);

    let answer = client
        .call(Method::POST, "/api/v1/setup/install", Some(json!({})))
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    assert_eq!(
        answer.json(),
        json!({"public_url": "http://127.0.0.1:8080", "joined": false})
    );
    assert!(home.path().join(".env").exists());
    installed.changed().await.unwrap();
    assert!(installed.borrow().is_some());

    // The same server now runs the application.
    let status = client.call(Method::GET, "/api/v1/setup/status", None).await;
    assert_eq!(status.json(), json!({"setup_required": false}));
    for (method, path) in [
        (Method::POST, "/api/v1/setup/server"),
        (Method::GET, "/api/v1/setup/review"),
        (Method::POST, "/api/v1/setup/install"),
        (Method::POST, "/api/v1/setup/unlock"),
    ] {
        let body = (method == Method::POST).then(|| json!({"secret": SECRET, "public_url": "", "bind_host": "", "port": 1, "behind_proxy": false}));
        problem(
            &client.call(method, path, body).await,
            StatusCode::NOT_FOUND,
        );
    }
    assert_eq!(
        client.call(Method::GET, "/readyz", None).await.json(),
        json!({"status": "ready"})
    );
    let login = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            Some(json!({"email": "ADA@example.com", "password": PASSWORD})),
        )
        .await;
    assert_eq!(login.status, StatusCode::OK);
    assert_eq!(login.json()["user"]["role"], "admin");
}

#[tokio::test]
async fn the_secret_is_rate_limited() {
    let home = tempfile::tempdir().unwrap();
    let (app, clock) = setup_app(home.path());
    let mut client = Client::new(router(app.clone()));
    for _ in 0..5 {
        let answer = client
            .call(
                Method::POST,
                "/api/v1/setup/unlock",
                Some(json!({"secret": "wrong"})),
            )
            .await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    let answer = client
        .call(
            Method::POST,
            "/api/v1/setup/unlock",
            Some(json!({"secret": SECRET})),
        )
        .await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(answer.header(header::RETRY_AFTER), "900");
    // Another address is not affected, and the window passes.
    let mut other = Client::new(router(app.clone()));
    other.ip = "10.0.0.2";
    assert_eq!(
        other
            .call(
                Method::POST,
                "/api/v1/setup/unlock",
                Some(json!({"secret": SECRET}))
            )
            .await
            .status,
        StatusCode::OK
    );
    clock.advance(901);
    assert_eq!(
        client
            .call(
                Method::POST,
                "/api/v1/setup/unlock",
                Some(json!({"secret": SECRET}))
            )
            .await
            .status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn only_the_newest_wizard_sessions_are_kept() {
    let home = tempfile::tempdir().unwrap();
    let (app, _clock) = setup_app(home.path());
    let mut first = unlocked(&app).await;
    for _ in 0..8 {
        unlocked(&app).await;
    }
    let answer = first
        .call(Method::POST, "/api/v1/setup/server", Some(server_step()))
        .await;
    problem(&answer, StatusCode::UNAUTHORIZED);
}

async fn answered(app: &App, database: Value) -> Client {
    let mut client = unlocked(app).await;
    for (path, body) in [
        ("/api/v1/setup/server", server_step()),
        ("/api/v1/setup/database", database),
        ("/api/v1/setup/admin", admin_step()),
    ] {
        assert_eq!(
            client.call(Method::POST, path, Some(body)).await.status,
            StatusCode::NO_CONTENT,
            "{path}"
        );
    }
    client
}

#[tokio::test]
async fn an_existing_email_is_a_field_error() {
    let world = World::new().await;
    // A member, and no admin: the database is not set up.
    world.user("ada@example.com", Role::Member).await;
    let home = tempfile::tempdir().unwrap();
    let (app, _clock) = setup_app(home.path());
    let db_path = world.t.dir.path().join("test.db").display().to_string();
    let mut client = answered(&app, json!({"kind": "sqlite", "path": db_path})).await;
    let answer = client
        .call(Method::POST, "/api/v1/setup/install", Some(json!({})))
        .await;
    let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json["errors"]["email"],
        "That email already has an account in this database."
    );
    assert!(!home.path().join(".env").exists());
}

/// A second server set up on a database another one set up already joins
/// it: it creates no account and serves the installation
/// (docs/adr/0024-several-instances.md).
#[tokio::test]
async fn a_database_set_up_already_is_joined() {
    let world = World::new().await;
    world.user("eve@example.com", Role::Admin).await;
    let home = tempfile::tempdir().unwrap();
    let (app, _clock) = setup_app(home.path());
    let db_path = world.t.dir.path().join("test.db").display().to_string();
    let mut client = answered(&app, json!({"kind": "sqlite", "path": db_path})).await;
    let answer = client
        .call(Method::POST, "/api/v1/setup/install", Some(json!({})))
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    assert_eq!(answer.json()["joined"], true);
    assert!(home.path().join(".env").exists());
    assert!(app.ready_state().await.is_ok());
    assert_eq!(world.t.db.count_users().await.unwrap(), 1);
    let (events, _) = world.t.db.list_events(10, 0).await.unwrap();
    assert_eq!(events[0].action, "setup.joined");
    assert_eq!(events[0].target, None);
}

/// Two servers set up on one empty PostgreSQL database at the same moment:
/// one creates the admin, the other waits for it and joins, and both serve
/// the installation (docs/adr/0024-several-instances.md).
#[tokio::test]
async fn two_servers_set_up_on_one_empty_database_at_once() {
    let Some(empty) = testkit::postgres_empty().await else {
        return;
    };
    let url = empty.database.url().expose().to_string();
    let homes = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let (first, _first_clock) = setup_app(homes[0].path());
    let (second, _second_clock) = setup_app(homes[1].path());
    let database = json!({"kind": "postgres", "url": url});
    let mut one = answered(&first, database.clone()).await;
    let mut two = answered(&second, database).await;
    let install = Some(json!({}));
    let (a, b) = tokio::join!(
        one.call(Method::POST, "/api/v1/setup/install", install.clone()),
        two.call(Method::POST, "/api/v1/setup/install", install.clone()),
    );
    assert_eq!((a.status, b.status), (StatusCode::OK, StatusCode::OK));
    let mut joined = [a.json()["joined"].clone(), b.json()["joined"].clone()];
    joined.sort_by_key(|value| value.as_bool());
    assert_eq!(joined, [json!(false), json!(true)]);
    assert!(first.ready_state().await.is_ok());
    assert!(second.ready_state().await.is_ok());
    assert_eq!(empty.db.count_users().await.unwrap(), 1);
}

#[tokio::test]
async fn a_failed_install_is_a_conflict() {
    let home = tempfile::tempdir().unwrap();
    let missing = home.path().join("missing");
    let (clock, source) = TestClock::new();
    let _ = clock;
    let app = App::setup(missing.clone(), HashMap::new(), SECRET.into(), source);
    let db_path = home.path().join("app.db").display().to_string();
    let mut client = answered(&app, json!({"kind": "sqlite", "path": db_path})).await;
    let answer = client
        .call(Method::POST, "/api/v1/setup/install", Some(json!({})))
        .await;
    let json = problem(&answer, StatusCode::CONFLICT);
    assert!(
        json["detail"]
            .as_str()
            .unwrap()
            .starts_with("Cannot write .env"),
        "{json}"
    );
}
