// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use hywarp_config::DatabaseKind;
use hywarp_db::testkit;

const NOW: i64 = 1_700_000_000;

fn server() -> ServerAnswers {
    check_server("https://app.example.com", "127.0.0.1", 8080, true).unwrap()
}

fn admin() -> AdminAnswers {
    check_admin("Ada", "Ada@Example.com", "correct horse battery").unwrap()
}

#[test]
fn server_step() {
    let answers = server();
    assert_eq!(answers.public_url.as_str(), "https://app.example.com");
    assert_eq!(answers.port, 8080);
    assert!(answers.behind_proxy);
    let errors = check_server("ftp://x", "localhost", 0, false).unwrap_err();
    assert_eq!(
        errors,
        FieldErrors::from([
            (
                "bind_host",
                "Enter an IP address, such as 0.0.0.0 or 127.0.0.1.".into()
            ),
            ("port", "Use a port between 1 and 65535.".into()),
            (
                "public_url",
                "The public URL must start with http:// or https://.".into()
            ),
        ])
    );
    let errors = check_server("http://a", "::1", 70_000, false).unwrap_err();
    assert_eq!(errors.keys().copied().collect::<Vec<_>>(), ["port"]);
}

#[test]
fn admin_step() {
    let answers = admin();
    assert_eq!(
        (answers.name.as_str(), answers.email.as_str()),
        ("Ada", "ada@example.com")
    );
    assert_eq!(answers.password.expose(), "correct horse battery");
    let errors = check_admin(" ", "nope", "short").unwrap_err();
    assert_eq!(
        errors,
        FieldErrors::from([
            ("email", "Enter a valid email address.".into()),
            ("name", "Use 1 to 100 characters.".into()),
            ("password", "Use at least 12 characters.".into()),
        ])
    );
}

#[test]
fn emails_and_names() {
    for good in ["a@b.co", " A@B.CO "] {
        assert_eq!(check_email(good), Ok("a@b.co".into()), "{good}");
    }
    let long = format!("{}@b.co", "a".repeat(250));
    for bad in [
        "",
        "a",
        "@b.co",
        "a@b",
        "a@b.",
        "a@.co",
        "a b@c.co",
        "a@b@c.co",
        long.as_str(),
    ] {
        assert!(check_email(bad).is_err(), "{bad}");
    }
    assert_eq!(check_name(" Ada "), Ok("Ada".into()));
    assert_eq!(check_name(&"x".repeat(100)), Ok("x".repeat(100)));
    assert!(check_name(&"x".repeat(101)).is_err());
}

#[tokio::test]
async fn database_step() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let sqlite = check_database("sqlite", "data.db", home).await.unwrap();
    assert_eq!(sqlite.kind(), DatabaseKind::Sqlite);
    let err = check_database("oracle", "x", home).await.unwrap_err();
    assert_eq!(
        err,
        FieldErrors::from([("kind", format!("Choose one of: {DATABASE_KINDS}."))])
    );
    let err = check_database("postgres", "sqlite://x.db", home)
        .await
        .unwrap_err();
    assert_eq!(
        err,
        FieldErrors::from([(
            "url",
            "Start the URL with postgres:// or postgresql://.".into()
        )])
    );
    let err = check_database("sqlite", "", home).await.unwrap_err();
    assert_eq!(
        err,
        FieldErrors::from([("path", "Enter a file path.".into())])
    );
    std::fs::write(home.join("file"), "").unwrap();
    let err = check_database("sqlite", "file/x.db", home)
        .await
        .unwrap_err();
    assert!(
        err.get("path")
            .is_some_and(|m| m.starts_with("Could not connect: ")),
        "{err:?}"
    );
    if let Ok(url) = std::env::var(testkit::POSTGRES_ENV) {
        let pg = check_database("postgres", &url, home).await.unwrap();
        assert_eq!(pg.kind(), DatabaseKind::Postgres);
    }
}

#[test]
fn connect_messages() {
    assert_eq!(connect_message(&DbError::Failed("boom".into())), "boom");
    assert_eq!(
        connect_message(&DbError::Conflict),
        "the value is already taken"
    );
}

#[test]
fn review_needs_every_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut answers = Answers::default();
    assert_eq!(answers.review(), None);
    answers.server = Some(server());
    answers.admin = Some(admin());
    assert_eq!(answers.review(), None);
    answers.admin = None;
    answers.database = Some(Database::parse("sqlite://first.db", dir.path()).unwrap());
    assert_eq!(answers.review(), None);
    answers.admin = Some(admin());
    let database = Database::parse("sqlite://app.db", dir.path()).unwrap();
    answers.database = Some(database.clone());
    assert_eq!(
        answers.review(),
        Some(Review {
            public_url: "https://app.example.com".into(),
            bind_host: "127.0.0.1".into(),
            port: 8080,
            behind_proxy: true,
            database: database.masked(),
            admin_email: "ada@example.com".into(),
        })
    );
}

fn answers(database: Database) -> Answers {
    Answers {
        server: Some(server()),
        database: Some(database),
        admin: Some(admin()),
    }
}

#[tokio::test]
async fn install_writes_env_last() {
    for t in testkit::all().await {
        let home = tempfile::tempdir().unwrap();
        let Install { config, db, joined } = install(
            home.path(),
            &HashMap::new(),
            &answers(t.database.clone()),
            NOW,
        )
        .await
        .unwrap();
        assert!(!joined);
        assert_eq!(config.server.port, 8080);
        assert_eq!(config.database, t.database);
        let ada = db
            .credentials_by_email("ada@example.com")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ada.user.role, Role::Admin);
        assert!(hywarp_auth::verify_password(
            &ada.password_hash,
            "correct horse battery"
        ));
        // A second server installing into the same database joins it: it
        // writes its own `.env` and creates no account.
        let again = tempfile::tempdir().unwrap();
        let mut other = answers(t.database.clone());
        other.admin = Some(AdminAnswers {
            email: "bob@example.com".into(),
            ..admin()
        });
        let second = install(again.path(), &HashMap::new(), &other, NOW)
            .await
            .unwrap();
        assert!(second.joined);
        assert_eq!(second.config.database, t.database);
        assert!(again.path().join(".env").exists());
        assert_eq!(db.count_users().await.unwrap(), 1);
        second.db.close().await;
    }
}

#[tokio::test]
async fn install_without_an_admin_keeps_emails_unique() {
    for t in testkit::all().await {
        let member = hywarp_db::NewUser {
            email: "ada@example.com",
            name: "Ada",
            role: Role::Member,
            password_hash: "hash",
            change: hywarp_db::Change { at: NOW, by: None },
            email_verified: true,
        };
        t.db.create_user(&member).await.unwrap();
        let again = tempfile::tempdir().unwrap();
        let err = install(
            again.path(),
            &HashMap::new(),
            &answers(t.database.clone()),
            NOW,
        )
        .await
        .unwrap_err();
        assert_eq!(err, InstallError::EmailTaken);
        assert!(!again.path().join(".env").exists());
    }
}

#[tokio::test]
async fn install_failures() {
    let home = tempfile::tempdir().unwrap();
    let none = HashMap::new();
    assert_eq!(
        install(home.path(), &none, &Answers::default(), NOW)
            .await
            .unwrap_err(),
        InstallError::Incomplete
    );

    std::fs::write(home.path().join("file"), "").unwrap();
    let unreachable = Database::sqlite(Path::new("file/x.db"), home.path()).unwrap();
    let err = install(home.path(), &none, &answers(unreachable), NOW)
        .await
        .unwrap_err();
    assert!(
        err.to_string()
            .starts_with("Cannot connect to the database: "),
        "{err}"
    );

    // Migrations that cannot apply: the table exists, its record does not.
    let t = testkit::sqlite().await;
    let broken = t.database.clone();
    sqlx_reset(&t).await;
    let err = install(home.path(), &none, &answers(broken), NOW)
        .await
        .unwrap_err();
    assert!(
        err.to_string().starts_with("Cannot migrate the database: "),
        "{err}"
    );

    // The users table is gone, so the admin cannot be created.
    let t = testkit::sqlite().await;
    drop_users(&t).await;
    let err = install(home.path(), &none, &answers(t.database.clone()), NOW)
        .await
        .unwrap_err();
    assert!(
        err.to_string().starts_with("Cannot create the admin: "),
        "{err}"
    );

    let t = testkit::sqlite().await;
    let err = install(
        &home.path().join("missing"),
        &none,
        &answers(t.database.clone()),
        NOW,
    )
    .await
    .unwrap_err();
    assert!(err.to_string().starts_with("Cannot write .env: "), "{err}");

    let t = testkit::sqlite().await;
    let bad_port = HashMap::from([("PORT".to_string(), "0".to_string())]);
    let other = tempfile::tempdir().unwrap();
    let err = install(other.path(), &bad_port, &answers(t.database.clone()), NOW)
        .await
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Cannot read .env back: PORT must be between 1 and 65535."
    );

    assert_eq!(
        InstallError::Incomplete.to_string(),
        "Every step must be answered first."
    );
    assert_eq!(
        InstallError::EmailTaken.to_string(),
        "That email already has an account in this database."
    );
}

/// Runs raw SQL against a SQLite test database through its own connection.
async fn raw(t: &testkit::TestDb, sql: &'static str) {
    let db = Db::connect(&t.database).await.unwrap();
    db.execute_raw_for_tests(sql).await;
    db.close().await;
}

async fn sqlx_reset(t: &testkit::TestDb) {
    raw(t, "DELETE FROM _sqlx_migrations").await;
}

async fn drop_users(t: &testkit::TestDb) {
    raw(t, "DROP TABLE sessions").await;
    raw(t, "DROP TABLE users").await;
}
