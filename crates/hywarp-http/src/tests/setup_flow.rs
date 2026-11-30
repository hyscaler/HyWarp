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
        json!({"public_url": "http://127.0.0.1:8080"})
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
async fn an_existing_admin_email_is_a_field_error() {
    let world = World::new().await;
    world.user("ada@example.com", Role::Admin).await;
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
