// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit::{self, TestDb};
use std::path::Path;

const NOW: i64 = 1_700_000_000;
/// A change made by nobody signed in, at `NOW`.
const CHANGE: Change = Change { at: NOW, by: None };

/// A change by `by` at `at`.
fn by(by: i64, at: i64) -> Change {
    Change { at, by: Some(by) }
}

/// Deletes a user, as the build deletes them.
async fn delete(db: &Db, id: i64, change: &Change) -> bool {
    let deleted = db.delete_user(id, change).await;
    deleted.unwrap().is_some()
}

async fn admin(db: &Db, email: &str) -> User {
    db.create_user(&NewUser {
        email,
        name: " Ada ",
        role: Role::Admin,
        password_hash: "hash",
        change: CHANGE,
        email_verified: true,
    })
    .await
    .unwrap()
}

fn label(test: &TestDb) -> String {
    format!("{:?}", test.db.backend().kind())
}

#[tokio::test]
async fn every_configured_engine_is_tested() {
    let kinds: Vec<DatabaseKind> = testkit::all()
        .await
        .iter()
        .map(|t| t.db.backend().kind())
        .collect();
    let mut expected = vec![DatabaseKind::Sqlite];
    let servers = [(testkit::POSTGRES_ENV, DatabaseKind::Postgres)];
    for (env, kind) in servers {
        if std::env::var(env).is_ok() {
            expected.push(kind);
        } else {
            eprintln!("{env} not set: that engine is not tested");
        }
    }
    assert_eq!(kinds, expected);
}

#[tokio::test]
async fn users() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        db.ping().await.unwrap();
        // Migrating again is a no-op.
        db.migrate().await.unwrap();
        assert_eq!(db.count_users().await.unwrap(), 0, "{which}");
        let ada = admin(db, " Ada@Example.COM ").await;
        assert_eq!(
            ada,
            User {
                id: ada.id,
                email: "ada@example.com".into(),
                name: "Ada".into(),
                role: Role::Admin,
                totp_enabled: false,
                disabled: false,
                created_at: NOW,
                updated_at: NOW,
                created_by: None,
                updated_by: None,
                email_verified_at: Some(NOW),
                last_login_at: None,
            },
            "{which}"
        );
        assert_eq!(
            db.create_user(&NewUser {
                email: "ADA@example.com",
                name: "Other",
                role: Role::Member,
                password_hash: "x",
                change: CHANGE,
                email_verified: true,
            })
            .await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert_eq!(db.user(ada.id).await.unwrap(), Some(ada.clone()));
        assert_eq!(db.user(ada.id + 1000).await.unwrap(), None);
        let creds = db
            .credentials_by_email("ADA@example.com ")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(creds.user, ada);
        assert_eq!(creds.password_hash, "hash");
        assert_eq!((creds.totp_secret, creds.totp_last_step), (None, None));
        assert_eq!(
            db.credentials(ada.id).await.unwrap().map(|c| c.user),
            Some(ada.clone())
        );
        assert_eq!(db.credentials(-1).await.unwrap(), None);
        assert_eq!(
            db.credentials_by_email("nobody@example.com").await.unwrap(),
            None
        );

        db.set_password(ada.id, "hash2", &CHANGE).await.unwrap();
        db.record_login(ada.id, NOW + 5).await.unwrap();
        let creds = db.credentials(ada.id).await.unwrap().unwrap();
        assert_eq!(creds.password_hash, "hash2");
        assert_eq!(creds.user.last_login_at, Some(NOW + 5));

        // TOTP: pending secret, enabled, replay guard, cleared.
        db.set_totp(ada.id, Some("SECRET"), false, &CHANGE)
            .await
            .unwrap();
        let creds = db.credentials(ada.id).await.unwrap().unwrap();
        assert_eq!(creds.totp_secret.as_deref(), Some("SECRET"));
        assert!(!creds.user.totp_enabled);
        db.set_totp(ada.id, Some("SECRET"), true, &CHANGE)
            .await
            .unwrap();
        assert!(db.use_totp_step(ada.id, 10).await.unwrap(), "{which}");
        assert!(!db.use_totp_step(ada.id, 10).await.unwrap(), "{which}");
        assert!(!db.use_totp_step(ada.id, 9).await.unwrap(), "{which}");
        assert!(db.use_totp_step(ada.id, 11).await.unwrap(), "{which}");
        let creds = db.credentials(ada.id).await.unwrap().unwrap();
        assert!(creds.user.totp_enabled);
        assert_eq!(creds.totp_last_step, Some(11));
        db.set_totp(ada.id, None, false, &CHANGE).await.unwrap();
        let creds = db.credentials(ada.id).await.unwrap().unwrap();
        assert_eq!((creds.totp_secret, creds.totp_last_step), (None, None));

        // Patches change only what they name.
        let bob = db
            .create_user(&NewUser {
                email: "bob@example.com",
                name: "Bob",
                role: Role::Member,
                password_hash: "x",
                change: by(ada.id, NOW + 1),
                email_verified: true,
            })
            .await
            .unwrap();
        assert_eq!(db.count_active_admins().await.unwrap(), 1);
        let patched = db
            .update_user(
                bob.id,
                &UserPatch {
                    name: Some(" Robert "),
                    role: Some(Role::Admin),
                    disabled: None,
                },
                &by(ada.id, NOW + 2),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (patched.name.as_str(), patched.role, patched.disabled),
            ("Robert", Role::Admin, false)
        );
        assert_eq!(db.count_active_admins().await.unwrap(), 2);
        let patched = db
            .update_user(
                bob.id,
                &UserPatch {
                    disabled: Some(true),
                    ..UserPatch::default()
                },
                &by(ada.id, NOW + 3),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (patched.name.as_str(), patched.role, patched.disabled),
            ("Robert", Role::Admin, true)
        );
        assert_eq!(db.count_active_admins().await.unwrap(), 1);
        assert_eq!(
            db.update_user(-1, &UserPatch::default(), &CHANGE)
                .await
                .unwrap(),
            None
        );

        let (page, total) = db.list_users(1, 1).await.unwrap();
        assert_eq!(total, 2);
        assert_eq!(page.iter().map(|u| u.id).collect::<Vec<_>>(), [bob.id]);
        let (page, _) = db.list_users(10, 0).await.unwrap();
        assert_eq!(page.len(), 2);

        assert_eq!(
            (patched.created_by, patched.updated_by, patched.updated_at),
            (Some(ada.id), Some(ada.id), NOW + 3),
            "{which}"
        );
        assert_eq!(patched.updated_at, NOW + 3, "{which}");
        assert!(delete(db, bob.id, &by(ada.id, NOW + 4)).await);
        assert!(!delete(db, bob.id, &CHANGE).await);
        assert_eq!(db.count_users().await.unwrap(), 1);
        assert_eq!(db.user(bob.id).await.unwrap(), None);
    }
}

fn new_session<'a>(token_hash: &'a str, user_id: i64, expires_at: i64) -> NewSession<'a> {
    NewSession {
        token_hash,
        user_id,
        csrf_token: "csrf",
        mfa_pending: true,
        now: NOW,
        expires_at,
        ip: "127.0.0.1",
        user_agent: "test",
    }
}

#[tokio::test]
async fn sessions() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = admin(db, "ada@example.com").await;
        db.create_session(&new_session("a", ada.id, NOW + 100))
            .await
            .unwrap();
        db.create_session(&new_session("b", ada.id, NOW + 100))
            .await
            .unwrap();
        db.create_session(&new_session("old", ada.id, NOW - 1))
            .await
            .unwrap();
        assert_eq!(
            db.create_session(&new_session("a", ada.id, NOW)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        let a = db.session("a", NOW).await.unwrap().unwrap();
        assert_eq!(
            a,
            Session {
                token_hash: "a".into(),
                user_id: ada.id,
                csrf_token: "csrf".into(),
                mfa_pending: true,
                created_at: NOW,
                expires_at: NOW + 100,
            }
        );
        // Expired sessions are not found, and are swept.
        assert_eq!(db.session("a", NOW + 100).await.unwrap(), None);
        assert_eq!(db.session("old", NOW).await.unwrap(), None);
        assert_eq!(db.delete_expired_sessions(NOW).await.unwrap(), 1, "{which}");

        db.refresh_session("a", NOW + 10, NOW + 500).await.unwrap();
        let a = db.session("a", NOW + 200).await.unwrap().unwrap();
        assert!(!a.mfa_pending);
        assert_eq!(a.expires_at, NOW + 500);

        db.create_session(&new_session("c", ada.id, NOW + 100))
            .await
            .unwrap();
        assert_eq!(
            db.delete_user_sessions(ada.id, Some("a")).await.unwrap(),
            2,
            "{which}"
        );
        assert!(db.session("a", NOW).await.unwrap().is_some());
        assert_eq!(
            db.delete_user_sessions(ada.id, None).await.unwrap(),
            1,
            "{which}"
        );
        assert!(db.session("a", NOW).await.unwrap().is_none());

        db.create_session(&new_session("d", ada.id, NOW + 100))
            .await
            .unwrap();
        db.delete_session("d").await.unwrap();
        assert!(db.session("d", NOW).await.unwrap().is_none());

        // Deleting the user deletes their sessions (foreign keys are on).
        db.create_session(&new_session("e", ada.id, NOW + 100))
            .await
            .unwrap();
        assert!(delete(db, ada.id, &CHANGE).await);
        assert!(db.session("e", NOW).await.unwrap().is_none(), "{which}");
    }
}

#[tokio::test]
async fn every_method_reports_failure() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    db.close().await;
    let failed = |result: Result<(), DbError>| {
        let err = result.unwrap_err();
        assert!(matches!(err, DbError::Failed(_)), "{err:?}");
        assert!(err.to_string().starts_with("database error: "), "{err}");
    };
    failed(db.ping().await);
    failed(db.migrate().await);
    failed(db.count_users().await.map(drop));
    failed(db.count_active_admins().await.map(drop));
    failed(
        db.create_user(&NewUser {
            email: "a",
            name: "a",
            role: Role::Member,
            password_hash: "a",
            change: CHANGE,
            email_verified: true,
        })
        .await
        .map(drop),
    );
    failed(db.user(1).await.map(drop));
    failed(db.credentials(1).await.map(drop));
    failed(db.credentials_by_email("a").await.map(drop));
    failed(db.list_users(1, 0).await.map(drop));
    failed(
        db.update_user(1, &UserPatch::default(), &CHANGE)
            .await
            .map(drop),
    );
    failed(db.delete_user(1, &CHANGE).await.map(drop));
    failed(db.set_password(1, "x", &CHANGE).await);
    failed(db.set_totp(1, None, false, &CHANGE).await);
    failed(db.set_email_verified(1, 0).await);
    failed(db.create_email_token("h", 1, "reset", 0, 1).await);
    failed(db.use_email_token("h", "reset", 0).await.map(drop));
    let token = NewApiToken {
        user_id: 1,
        name: "t",
        token_hash: "h",
        prefix: "p",
        expires_at: None,
        now: 0,
    };
    failed(db.create_api_token(&token).await.map(drop));
    failed(db.list_api_tokens(None).await.map(drop));
    failed(db.revoke_api_token(1, None, &CHANGE).await.map(drop));
    failed(db.api_token("h", 0).await.map(drop));
    failed(db.touch_api_token(1, 0).await);
    failed(db.list_deleted_users(1, 0).await.map(drop));
    failed(db.restore_user(1, &CHANGE).await.map(drop));
    failed(db.user_history(1).await.map(drop));
    failed(db.use_totp_step(1, 1).await.map(drop));
    failed(db.record_login(1, 1).await);
    failed(db.create_session(&new_session("a", 1, 1)).await);
    failed(db.session("a", 1).await.map(drop));
    failed(db.refresh_session("a", 1, 1).await);
    failed(db.delete_session("a").await);
    failed(db.delete_user_sessions(1, None).await.map(drop));
    failed(db.delete_expired_sessions(1).await.map(drop));
    let event = NewEvent {
        at: 0,
        actor: None,
        token: None,
        action: "a",
        target: None,
        ip: None,
        workspace_id: None,
        detail: None,
    };
    failed(db.record_event(&event).await);
    failed(db.list_events(1, 0).await.map(drop));
    failed(db.list_activity(1, 1, 0).await.map(drop));
    failed(db.delete_events_before(1).await.map(drop));
    failed(db.clear_event_ips_before(1).await.map(drop));
}

#[tokio::test]
async fn activity_is_kept_per_workspace() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = admin(db, "ada@example.com").await;
        let events: [(Option<i64>, &str, Option<&str>); 5] = [
            (Some(7), "link.created", Some("promo")),
            (Some(8), "link.created", Some("theirs")),
            (None, "login", None),
            (Some(7), "member.joined", Some("bob@example.com")),
            (Some(7), "organization.deleted", None),
        ];
        for (n, (workspace_id, action, detail)) in (1..).zip(events) {
            db.record_event(&NewEvent {
                at: NOW + n,
                actor: Some(&ada),
                token: None,
                action,
                target: Some("link:1"),
                ip: Some("10.0.0.1"),
                workspace_id,
                detail,
            })
            .await
            .unwrap();
        }
        let (page, total) = db.list_activity(7, 2, 0).await.unwrap();
        assert_eq!(total, 3, "{which}");
        assert_eq!(
            page,
            vec![
                Activity {
                    id: page[0].id,
                    created_at: NOW + 5,
                    created_by: Some(ada.id),
                    created_by_email: Some("ada@example.com".into()),
                    token_name: None,
                    action: "organization.deleted".into(),
                    target: Some("link:1".into()),
                    detail: None,
                },
                Activity {
                    id: page[1].id,
                    created_at: NOW + 4,
                    created_by: Some(ada.id),
                    created_by_email: Some("ada@example.com".into()),
                    token_name: None,
                    action: "member.joined".into(),
                    target: Some("link:1".into()),
                    detail: Some("bob@example.com".into()),
                },
            ],
            "{which}"
        );
        assert!(page[0].id > page[1].id, "{which}");
        let (rest, _) = db.list_activity(7, 2, 2).await.unwrap();
        let details: Vec<Option<&str>> = rest.iter().map(|e| e.detail.as_deref()).collect();
        assert_eq!(details, [Some("promo")], "{which}");
        // Another workspace sees its own, and events of no workspace
        // belong to nobody's.
        let (theirs, total) = db.list_activity(8, 10, 0).await.unwrap();
        assert_eq!(
            (theirs[0].detail.as_deref(), theirs.len(), total),
            (Some("theirs"), 1, 1),
            "{which}"
        );
        assert_eq!(db.list_activity(9, 10, 0).await.unwrap(), (vec![], 0));
        // The site-wide log still holds them all.
        assert_eq!(db.list_events(10, 0).await.unwrap().1, 5, "{which}");
    }
}

#[tokio::test]
async fn audit_events() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = admin(db, "ada@example.com").await;
        for (n, actor) in [(1, Some(&ada)), (2, None)] {
            db.record_event(&NewEvent {
                at: NOW + n,
                actor,
                token: None,
                action: "user.created",
                target: Some("user:7"),
                ip: Some("10.0.0.1"),
                workspace_id: None,
                detail: None,
            })
            .await
            .unwrap();
        }
        let (events, total) = db.list_events(10, 0).await.unwrap();
        assert_eq!(total, 2, "{which}");
        assert_eq!(
            events,
            vec![
                Event {
                    id: events[0].id,
                    created_at: NOW + 2,
                    created_by: None,
                    created_by_email: None,
                    token_name: None,
                    action: "user.created".into(),
                    target: Some("user:7".into()),
                    ip: Some("10.0.0.1".into()),
                },
                Event {
                    id: events[1].id,
                    created_at: NOW + 1,
                    created_by: Some(ada.id),
                    created_by_email: Some("ada@example.com".into()),
                    token_name: None,
                    action: "user.created".into(),
                    target: Some("user:7".into()),
                    ip: Some("10.0.0.1".into()),
                },
            ],
            "{which}"
        );
        // Newest first, a page at a time.
        let (page, _) = db.list_events(1, 1).await.unwrap();
        assert_eq!(page[0].created_at, NOW + 1, "{which}");
        // Events outlive their users.
        assert!(delete(db, ada.id, &CHANGE).await);
        assert_eq!(db.list_events(10, 0).await.unwrap().1, 2, "{which}");
        // An organization token's event names the token, as its negated
        // ID and its name, never a person.
        db.record_event(&NewEvent {
            at: NOW + 3,
            actor: None,
            token: Some((5, "Deploy")),
            action: "link.created",
            target: Some("link:1"),
            ip: Some("10.0.0.1"),
            workspace_id: Some(7),
            detail: Some("promo"),
        })
        .await
        .unwrap();
        let (events, _) = db.list_events(1, 0).await.unwrap();
        assert_eq!(
            (
                events[0].created_by,
                events[0].created_by_email.as_deref(),
                events[0].token_name.as_deref()
            ),
            (Some(-5), None, Some("Deploy")),
            "{which}"
        );
        let (activity, _) = db.list_activity(7, 1, 0).await.unwrap();
        assert_eq!(
            (activity[0].created_by, activity[0].token_name.as_deref()),
            (Some(-5), Some("Deploy")),
            "{which}"
        );
    }
}

#[tokio::test]
async fn old_audit_events_lose_their_address_and_then_go() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        for (n, ip) in [(0, Some("10.0.0.1")), (1, None), (2, Some("10.0.0.2"))] {
            db.record_event(&NewEvent {
                at: NOW + n,
                actor: None,
                token: None,
                action: "user.signed_in",
                target: None,
                ip,
                workspace_id: Some(7),
                detail: None,
            })
            .await
            .unwrap();
        }
        let ips = || async {
            let (events, _) = db.list_events(10, 0).await.unwrap();
            events.into_iter().map(|event| event.ip).collect::<Vec<_>>()
        };
        assert_eq!(db.clear_event_ips_before(NOW).await, Ok(0), "{which}");
        // Before a time, not at it; an event without one is not written.
        assert_eq!(db.clear_event_ips_before(NOW + 2).await, Ok(1), "{which}");
        assert_eq!(
            ips().await,
            [Some("10.0.0.2".into()), None, None],
            "{which}"
        );
        assert_eq!(db.clear_event_ips_before(NOW + 2).await, Ok(0), "{which}");
        // The events stay, in the log and in their organization's activity.
        assert_eq!(db.list_activity(7, 10, 0).await.unwrap().1, 3, "{which}");
        assert_eq!(db.delete_events_before(NOW).await, Ok(0), "{which}");
        assert_eq!(db.delete_events_before(NOW + 2).await, Ok(2), "{which}");
        let (left, total) = db.list_events(10, 0).await.unwrap();
        assert_eq!((left[0].created_at, total), (NOW + 2, 1), "{which}");
        assert_eq!(db.list_activity(7, 10, 0).await.unwrap().1, 1, "{which}");
    }
}

#[test]
fn token_actors_are_never_user_ids() {
    assert_eq!(token_actor(5), -5);
    assert_eq!(token_actor(1), -1);
}

#[tokio::test]
async fn unreachable_databases() {
    let dir = tempfile::tempdir().unwrap();
    // A SQLite file inside a file cannot be created.
    std::fs::write(dir.path().join("file"), "").unwrap();
    let database = Database::sqlite(Path::new("file/x.db"), dir.path()).unwrap();
    assert!(matches!(
        Db::connect(&database).await,
        Err(DbError::Failed(_))
    ));
}

#[tokio::test]
async fn a_migration_that_cannot_apply() {
    let t = testkit::sqlite().await;
    // A table the first migration would create, so its checksum record is
    // gone and the migration runs again and fails.
    sqlx::query("DELETE FROM _sqlx_migrations")
        .execute(&t.db.pool)
        .await
        .unwrap();
    assert!(matches!(t.db.migrate().await, Err(DbError::Failed(_))));
}

#[test]
fn roles() {
    for role in [Role::Admin, Role::Member] {
        assert_eq!(Role::parse(role.as_str()), Some(role));
    }
    assert_eq!(Role::parse("root"), None);
    assert_eq!(DbError::Conflict.to_string(), "the value is already taken");
}

#[test]
fn engine_specific_settings() {
    let home = Path::new("/srv");
    let pg = Database::parse("postgres://u@h/db", home).unwrap();
    let sqlite = Database::parse("sqlite://a.db", home).unwrap();
    assert_eq!(
        Backend(DatabaseKind::Postgres).url(&pg),
        "postgres://u@h/db"
    );
    assert_eq!(Backend(DatabaseKind::Postgres).max_connections(), 10);
    assert_eq!(
        Backend(DatabaseKind::Sqlite).url(&sqlite),
        format!("sqlite:{}?mode=rwc", home.join("a.db").display())
    );
    assert_eq!(Backend(DatabaseKind::Sqlite).max_connections(), 1);
    // A file at the root has no folder to create.
    let root = Database::parse("sqlite:///", home).unwrap();
    assert_eq!(Backend(DatabaseKind::Sqlite).prepare(&root), Ok(()));
}

#[test]
fn the_folder_of_a_sqlite_file_is_made_private() {
    let dir = tempfile::tempdir().unwrap();
    let database = Database::sqlite(Path::new("a/b/x.db"), dir.path()).unwrap();
    let folder = dir.path().join("a/b");
    // Only SQLite keeps its data in a folder here.
    assert_eq!(Backend(DatabaseKind::Postgres).prepare(&database), Ok(()));
    assert!(!folder.exists());
    assert_eq!(Backend(DatabaseKind::Sqlite).prepare(&database), Ok(()));
    assert!(folder.is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for made in [dir.path().join("a"), folder] {
            let mode = std::fs::metadata(&made).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "{}", made.display());
        }
    }
    // A folder that cannot be made is named in the error.
    std::fs::write(dir.path().join("file"), "").unwrap();
    let inside = Database::sqlite(Path::new("file/c/x.db"), dir.path()).unwrap();
    let err = Backend(DatabaseKind::Sqlite).prepare(&inside).unwrap_err();
    let expected = format!("cannot create {}: ", dir.path().join("file/c").display());
    assert!(
        matches!(&err, DbError::Failed(text) if text.starts_with(&expected)),
        "{err}"
    );
}

#[tokio::test]
async fn soft_deletes() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = admin(db, "ada@example.com").await;
        db.create_session(&new_session("s", ada.id, NOW + 100))
            .await
            .unwrap();
        assert!(delete(db, ada.id, &by(7, NOW + 1)).await, "{which}");
        // Gone from every read, and signed out.
        assert_eq!(db.user(ada.id).await.unwrap(), None, "{which}");
        assert_eq!(db.count_users().await.unwrap(), 0, "{which}");
        assert!(db.session("s", NOW).await.unwrap().is_none(), "{which}");
        let (deleted, total) = db.list_deleted_users(10, 0).await.unwrap();
        assert_eq!(total, 1, "{which}");
        assert_eq!(
            (
                deleted[0].user.id,
                deleted[0].deleted_at,
                deleted[0].deleted_by
            ),
            (ada.id, NOW + 1, Some(7)),
            "{which}"
        );
        // The email is free again while she is deleted.
        let again = admin(db, "ada@example.com").await;
        assert_eq!(
            db.restore_user(ada.id, &CHANGE).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert!(delete(db, again.id, &by(7, NOW + 2)).await, "{which}");
        let restored = db
            .restore_user(ada.id, &by(7, NOW + 3))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(restored.updated_at, NOW + 3, "{which}");
        assert_eq!(
            db.user(ada.id).await.unwrap(),
            Some(restored.clone()),
            "{which}"
        );
        // Only deleted users are restored; a live one is left as it was,
        // with no new version.
        let versions = db.user_history(ada.id).await.unwrap().len();
        assert_eq!(
            db.restore_user(ada.id, &by(8, NOW + 4)).await,
            Ok(None),
            "{which}"
        );
        assert_eq!(db.user(ada.id).await.unwrap(), Some(restored), "{which}");
        assert_eq!(
            db.user_history(ada.id).await.unwrap().len(),
            versions,
            "{which}"
        );
        assert_eq!(db.list_deleted_users(10, 0).await.unwrap().1, 1, "{which}");
    }
}

#[tokio::test]
async fn history() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = admin(db, "ada@example.com").await;
        let patch = UserPatch {
            name: Some("Ada L"),
            ..UserPatch::default()
        };
        db.update_user(ada.id, &patch, &by(ada.id, NOW + 1))
            .await
            .unwrap();
        db.set_totp(ada.id, Some("S"), true, &by(ada.id, NOW + 2))
            .await
            .unwrap();
        // A password change is a version too, without the hash.
        db.set_password(ada.id, "h2", &by(ada.id, NOW + 3))
            .await
            .unwrap();
        assert!(delete(db, ada.id, &by(9, NOW + 4)).await, "{which}");
        let versions = db.user_history(ada.id).await.unwrap();
        let summary: Vec<_> = versions
            .iter()
            .map(|v| {
                (
                    v.version,
                    v.change_type.as_str(),
                    v.changed_at,
                    v.changed_by,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (1, "created", NOW, None),
                (2, "updated", NOW + 1, Some(ada.id)),
                (3, "updated", NOW + 2, Some(ada.id)),
                (4, "updated", NOW + 3, Some(ada.id)),
                (5, "deleted", NOW + 4, Some(9)),
            ],
            "{which}"
        );
        assert_eq!(
            (versions[1].name.as_str(), versions[1].totp_enabled),
            ("Ada L", 0)
        );
        assert_eq!(versions[2].totp_enabled, 1, "{which}");
        // Deleting what is gone keeps nothing more.
        assert!(!delete(db, ada.id, &CHANGE).await, "{which}");
        assert_eq!(db.user_history(ada.id).await.unwrap().len(), 5, "{which}");
        assert_eq!(db.user_history(-1).await.unwrap(), Vec::new(), "{which}");
    }
}

/// A trigger that makes `event` fail.
fn fault(event: &str) -> String {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END")
}

/// Every step inside a write's transaction can fail; the write then fails
/// as a whole and changes nothing.
#[tokio::test]
async fn writes_failing_mid_transaction() {
    let failed = |result: Result<(), DbError>| {
        assert!(matches!(result, Err(DbError::Failed(_))), "{result:?}");
    };
    let patch = UserPatch {
        name: Some("New"),
        ..UserPatch::default()
    };
    let events = [
        // The updated_at stamp.
        "BEFORE UPDATE OF updated_at ON users",
        "BEFORE INSERT ON users_history",
    ];
    for event in events {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = admin(db, "ada@example.com").await;
        let bob = admin(db, "bob@example.com").await;
        assert!(delete(db, bob.id, &CHANGE).await);
        let sql: &'static str = fault(event).leak();
        db.execute_raw_for_tests(sql).await;
        failed(db.update_user(ada.id, &patch, &CHANGE).await.map(drop));
        failed(db.set_password(ada.id, "x", &CHANGE).await);
        failed(db.set_totp(ada.id, None, true, &CHANGE).await);
        failed(db.restore_user(bob.id, &CHANGE).await.map(drop));
        assert_eq!(
            db.user(ada.id).await.unwrap().unwrap().name,
            "Ada",
            "{event}"
        );
    }
}

#[tokio::test]
async fn creating_or_deleting_fails_as_a_whole() {
    // The read-back after the insert.
    let t = testkit::sqlite().await;
    t.db.execute_raw_for_tests(
        "CREATE TRIGGER f AFTER INSERT ON users BEGIN \
         UPDATE users SET created_at = 'poison' WHERE id = NEW.id; END",
    )
    .await;
    let created =
        t.db.create_user(&NewUser {
            email: "a@example.com",
            name: "A",
            role: Role::Member,
            password_hash: "h",
            change: CHANGE,
            email_verified: true,
        })
        .await;
    assert!(matches!(created, Err(DbError::Failed(_))), "{created:?}");
    assert_eq!(t.db.count_users().await.unwrap(), 0);

    let t = testkit::sqlite().await;
    let ada = admin(&t.db, "ada@example.com").await;
    let sql: &'static str = fault("BEFORE INSERT ON users_history").leak();
    t.db.execute_raw_for_tests(sql).await;
    let created =
        t.db.create_user(&NewUser {
            email: "b@example.com",
            name: "B",
            role: Role::Member,
            password_hash: "h",
            change: CHANGE,
            email_verified: true,
        })
        .await;
    assert!(matches!(created, Err(DbError::Failed(_))), "{created:?}");
    assert!(t.db.delete_user(ada.id, &CHANGE).await.is_err());
    assert_eq!(t.db.count_users().await.unwrap(), 1);

    // Ending the deleted user's sessions.
    let t = testkit::sqlite().await;
    let ada = admin(&t.db, "ada@example.com").await;
    t.db.create_session(&new_session("s", ada.id, NOW + 100))
        .await
        .unwrap();
    let sql: &'static str = fault("BEFORE DELETE ON sessions").leak();
    t.db.execute_raw_for_tests(sql).await;
    assert!(t.db.delete_user(ada.id, &CHANGE).await.is_err());
    assert!(t.db.user(ada.id).await.unwrap().is_some());
}

/// Each write's own statement failing.
#[tokio::test]
async fn writes_failing_at_their_statement() {
    let patch = UserPatch {
        name: Some("New"),
        ..UserPatch::default()
    };
    for event in [
        "BEFORE UPDATE OF name ON users",
        "BEFORE UPDATE OF password_hash ON users",
        "BEFORE UPDATE OF totp_secret ON users",
        "BEFORE UPDATE OF deleted_at ON users",
    ] {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = admin(db, "ada@example.com").await;
        let sql: &'static str = fault(event).leak();
        db.execute_raw_for_tests(sql).await;
        let results = [
            db.update_user(ada.id, &patch, &CHANGE).await.map(drop),
            db.set_password(ada.id, "x", &CHANGE).await,
            db.set_totp(ada.id, Some("S"), true, &CHANGE).await,
            db.delete_user(ada.id, &CHANGE).await.map(drop),
        ];
        assert_eq!(
            results.iter().filter(|r| r.is_err()).count(),
            1,
            "{event}: {results:?}"
        );
    }
}

#[tokio::test]
async fn api_tokens() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = admin(db, "ada@example.com").await;
        let bob = admin(db, "bob@example.com").await;
        let new = |user_id, hash: &'static str, expires_at| NewApiToken {
            user_id,
            name: "deploy",
            token_hash: hash,
            prefix: "hywarp_abcdef",
            expires_at,
            now: NOW,
        };
        let a = db.create_api_token(&new(ada.id, "ha", None)).await.unwrap();
        assert_eq!(
            a,
            ApiToken {
                id: a.id,
                user_id: ada.id,
                user_email: "ada@example.com".into(),
                name: "deploy".into(),
                prefix: "hywarp_abcdef".into(),
                created_at: NOW,
                last_used_at: None,
                expires_at: None,
            },
            "{which}"
        );
        let b = db
            .create_api_token(&new(bob.id, "hb", Some(NOW + 10)))
            .await
            .unwrap();
        // The same hash twice is refused.
        assert_eq!(
            db.create_api_token(&new(bob.id, "hb", None)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert_eq!(db.list_api_tokens(None).await.unwrap().len(), 2, "{which}");
        assert_eq!(
            db.list_api_tokens(Some(ada.id)).await.unwrap(),
            std::slice::from_ref(&a)
        );

        // In use until it expires.
        assert_eq!(
            db.api_token("hb", NOW).await.unwrap(),
            Some((b.id, bob.id, None)),
            "{which}"
        );
        assert_eq!(db.api_token("hb", NOW + 10).await.unwrap(), None, "{which}");
        db.touch_api_token(a.id, NOW + 5).await.unwrap();
        assert_eq!(
            db.api_token("ha", NOW + 5).await.unwrap(),
            Some((a.id, ada.id, Some(NOW + 5))),
            "{which}"
        );

        // Revoking: only the owner's own, or anyone's for an admin.
        assert!(
            !db.revoke_api_token(a.id, Some(bob.id), &CHANGE)
                .await
                .unwrap()
        );
        assert!(
            db.revoke_api_token(a.id, Some(ada.id), &by(ada.id, NOW + 6))
                .await
                .unwrap()
        );
        assert!(!db.revoke_api_token(a.id, None, &CHANGE).await.unwrap());
        assert!(db.revoke_api_token(b.id, None, &CHANGE).await.unwrap());
        assert_eq!(db.api_token("ha", NOW).await.unwrap(), None, "{which}");
        assert!(
            db.list_api_tokens(None).await.unwrap().is_empty(),
            "{which}"
        );
    }
}

#[tokio::test]
async fn email_links_and_confirmation() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        // A sign-up starts unconfirmed.
        let bob = db
            .create_user(&NewUser {
                email: "bob@example.com",
                name: "Bob",
                role: Role::Member,
                password_hash: "h",
                change: CHANGE,
                email_verified: false,
            })
            .await
            .unwrap();
        assert_eq!(bob.email_verified_at, None, "{which}");
        db.set_email_verified(bob.id, NOW + 1).await.unwrap();
        // Once only: the first time stays.
        db.set_email_verified(bob.id, NOW + 2).await.unwrap();
        let bob = db.user(bob.id).await.unwrap().unwrap();
        assert_eq!(bob.email_verified_at, Some(NOW + 1), "{which}");

        db.create_email_token("t1", bob.id, "reset", NOW, NOW + 60)
            .await
            .unwrap();
        // The wrong purpose, then too late, find nothing.
        assert_eq!(db.use_email_token("t1", "verify", NOW).await, Ok(None));
        assert_eq!(db.use_email_token("t1", "reset", NOW + 60).await, Ok(None));
        assert_eq!(
            db.use_email_token("t1", "reset", NOW + 59).await,
            Ok(Some(bob.id)),
            "{which}"
        );
        // Used once.
        assert_eq!(db.use_email_token("t1", "reset", NOW + 1).await, Ok(None));
        assert_eq!(db.use_email_token("none", "reset", NOW).await, Ok(None));
    }
}

#[tokio::test]
async fn email_link_lookup_failing() {
    let t = testkit::sqlite().await;
    let ada = admin(&t.db, "ada@example.com").await;
    t.db.create_email_token("t", ada.id, "reset", NOW, NOW + 60)
        .await
        .unwrap();
    // The token is used, then reading whose it was fails.
    t.db.execute_raw_for_tests(
        "CREATE TRIGGER f AFTER UPDATE OF used_at ON email_tokens BEGIN \
         UPDATE email_tokens SET user_id = 'poison' WHERE token_hash = NEW.token_hash; END",
    )
    .await;
    assert!(t.db.use_email_token("t", "reset", NOW).await.is_err());
    // Confirming inside a sign-up fails as a whole.
    let t = testkit::sqlite().await;
    let sql: &'static str = fault("BEFORE UPDATE OF email_verified_at ON users").leak();
    t.db.execute_raw_for_tests(sql).await;
    let created =
        t.db.create_user(&NewUser {
            email: "a@example.com",
            name: "A",
            role: Role::Member,
            password_hash: "h",
            change: CHANGE,
            email_verified: true,
        })
        .await;
    assert!(created.is_err());
    assert_eq!(t.db.count_users().await.unwrap(), 0);
}
