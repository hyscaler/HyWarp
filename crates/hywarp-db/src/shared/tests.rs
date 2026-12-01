// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit::{self, TestDb};
use crate::{Change, Role};

const NOW: i64 = 1_700_000_000;

fn label(test: &TestDb) -> String {
    format!("{:?}", test.db.backend().kind())
}

fn pending(expires_at: i64) -> SsoPending {
    SsoPending {
        verifier: "verifier".into(),
        nonce: "nonce".into(),
        redirect: "/links".into(),
        token_endpoint: "https://id.example/token".into(),
        expires_at,
    }
}

fn admin(email: &str) -> NewUser<'_> {
    NewUser {
        email,
        name: "Ada",
        role: Role::Admin,
        password_hash: "hash",
        change: Change { at: NOW, by: None },
        email_verified: true,
    }
}

#[tokio::test]
async fn a_sign_on_is_used_once_and_only_before_it_ends() {
    for t in testkit::all().await {
        let (db, which) = (&t.db, label(&t));
        db.create_sso_pending("a", &pending(NOW + 600), NOW)
            .await
            .unwrap();
        // The same state twice is refused.
        assert_eq!(
            db.create_sso_pending("a", &pending(NOW + 600), NOW).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert_eq!(db.take_sso_pending("b", NOW).await.unwrap(), None);
        assert_eq!(
            db.take_sso_pending("a", NOW + 599).await.unwrap(),
            Some(pending(NOW + 600)),
            "{which}"
        );
        assert_eq!(db.take_sso_pending("a", NOW).await.unwrap(), None);

        // At its end it is no longer used, and the sweep removes it then.
        db.create_sso_pending("c", &pending(NOW + 600), NOW)
            .await
            .unwrap();
        db.create_sso_pending("d", &pending(NOW + 601), NOW)
            .await
            .unwrap();
        assert_eq!(db.take_sso_pending("c", NOW + 600).await.unwrap(), None);
        assert_eq!(db.delete_expired_sso_pending(NOW + 599).await.unwrap(), 0);
        assert_eq!(db.delete_expired_sso_pending(NOW + 600).await.unwrap(), 1);
        assert_eq!(
            db.take_sso_pending("d", NOW + 600).await.unwrap(),
            Some(pending(NOW + 601)),
            "{which}"
        );
    }
}

#[tokio::test]
async fn racing_callbacks_take_a_sign_on_once() {
    for t in testkit::all().await {
        for round in 0..20 {
            let state = format!("state-{round}");
            t.db.create_sso_pending(&state, &pending(NOW + 600), NOW)
                .await
                .unwrap();
            let takers: Vec<_> = (0..4)
                .map(|_| {
                    let (db, state) = (t.db.clone(), state.clone());
                    tokio::spawn(async move { db.take_sso_pending(&state, NOW).await.unwrap() })
                })
                .collect();
            let mut taken = 0;
            for taker in takers {
                taken += usize::from(taker.await.unwrap().is_some());
            }
            assert_eq!(taken, 1, "{}", label(&t));
        }
    }
}

#[tokio::test]
async fn rate_attempts_count_within_their_window() {
    for t in testkit::all().await {
        let (db, which) = (&t.db, label(&t));
        assert_eq!(db.rate_attempts("k", NOW).await.unwrap(), (0, None));
        db.record_rate_attempt("k", NOW + 10).await.unwrap();
        db.record_rate_attempt("k", NOW + 20).await.unwrap();
        db.record_rate_attempt("other", NOW + 30).await.unwrap();
        assert_eq!(
            db.rate_attempts("k", NOW).await.unwrap(),
            (2, Some(NOW + 10)),
            "{which}"
        );
        // Only attempts after `since` count.
        assert_eq!(
            db.rate_attempts("k", NOW + 10).await.unwrap(),
            (1, Some(NOW + 20))
        );
        assert_eq!(db.rate_attempts("k", NOW + 20).await.unwrap(), (0, None));

        assert_eq!(db.delete_rate_attempts_before(NOW + 9).await.unwrap(), 0);
        assert_eq!(db.delete_rate_attempts_before(NOW + 10).await.unwrap(), 1);
        assert_eq!(db.rate_attempts("k", 0).await.unwrap(), (1, Some(NOW + 20)));

        db.clear_rate_attempts("k").await.unwrap();
        assert_eq!(db.rate_attempts("k", 0).await.unwrap(), (0, None));
        assert_eq!(
            db.rate_attempts("other", 0).await.unwrap(),
            (1, Some(NOW + 30)),
            "{which}"
        );
    }
}

#[tokio::test]
async fn every_blocked_host_change_counts_in_the_version() {
    for t in testkit::all().await {
        let (db, which) = (&t.db, label(&t));
        let change = Change { at: NOW, by: None };
        assert_eq!(db.blocklist_version().await.unwrap(), 0, "{which}");
        let host = db
            .create_blocked_host("evil.example", "", &change)
            .await
            .unwrap();
        assert_eq!(db.blocklist_version().await.unwrap(), 1);
        assert_eq!(
            db.create_blocked_host("evil.example", "", &change).await,
            Err(DbError::Conflict)
        );
        // A refused change counts nothing.
        assert_eq!(db.blocklist_version().await.unwrap(), 1, "{which}");
        assert!(db.delete_blocked_host(host.id, &change).await.unwrap());
        assert_eq!(db.blocklist_version().await.unwrap(), 2);
        assert!(
            db.restore_blocked_host(host.id, &change)
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(db.blocklist_version().await.unwrap(), 3, "{which}");
    }
}

#[tokio::test]
async fn a_failed_version_bump_undoes_the_change() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    db.execute_raw_for_tests(
        "CREATE TRIGGER f BEFORE UPDATE ON blocklist_version BEGIN \
         SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    let change = Change { at: NOW, by: None };
    assert!(
        db.create_blocked_host("evil.example", "", &change)
            .await
            .is_err()
    );
    assert!(db.blocked_hosts().await.unwrap().is_empty());
    db.execute_raw_for_tests("DROP TRIGGER f").await;
    assert_eq!(db.blocklist_version().await.unwrap(), 0);
}

/// Only PostgreSQL takes the install lock; SQLite serves one server.
#[test]
fn the_install_lock_is_postgres_only() {
    use hywarp_config::DatabaseKind;
    assert_eq!(
        crate::Backend(DatabaseKind::Postgres).install_lock(),
        Some("SELECT pg_advisory_lock($1)")
    );
    assert_eq!(crate::Backend(DatabaseKind::Sqlite).install_lock(), None);
}

#[tokio::test]
async fn install_creates_the_first_admin_and_then_joins() {
    for t in testkit::all().await {
        let (db, which) = (&t.db, label(&t));
        let Installed::Created(ada) = db.install(&admin("ada@example.com")).await.unwrap() else {
            panic!("{which}: no admin created");
        };
        assert_eq!(ada.email, "ada@example.com");
        assert_eq!(
            db.install(&admin("bob@example.com")).await.unwrap(),
            Installed::Joined,
            "{which}"
        );
        assert_eq!(db.count_users().await.unwrap(), 1);
    }
}

#[tokio::test]
async fn install_without_an_admin_reports_a_taken_email() {
    for t in testkit::all().await {
        let db = &t.db;
        let member = NewUser {
            role: Role::Member,
            ..admin("ada@example.com")
        };
        db.create_user(&member).await.unwrap();
        assert_eq!(
            db.install(&admin("ada@example.com")).await,
            Err(DbError::Conflict),
            "{}",
            label(&t)
        );
    }
}

#[tokio::test]
async fn install_reports_a_database_it_cannot_read() {
    for t in testkit::all().await {
        let db = &t.db;
        db.execute_raw_for_tests("ALTER TABLE users RENAME TO gone")
            .await;
        assert!(matches!(
            db.install(&admin("ada@example.com")).await,
            Err(DbError::Failed(_))
        ));
    }
}

#[tokio::test]
async fn two_servers_installing_at_once_make_one_admin() {
    let Some(empty) = testkit::postgres_empty().await else {
        return;
    };
    let other = Db::connect(&empty.database).await.unwrap();
    let install = |db: Db, email: &'static str| async move {
        db.migrate().await.unwrap();
        db.install(&admin(email)).await
    };
    let (first, second) = tokio::join!(
        install(empty.db.clone(), "ada@example.com"),
        install(other.clone(), "bob@example.com"),
    );
    let mut results = [first.unwrap(), second.unwrap()];
    results.sort_by_key(|done| matches!(done, Installed::Created(_)));
    assert_eq!(results[0], Installed::Joined);
    assert!(matches!(results[1], Installed::Created(_)));
    assert_eq!(empty.db.count_users().await.unwrap(), 1);
    // Both released the lock: a third install does not wait.
    assert_eq!(
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            other.install(&admin("eve@example.com"))
        )
        .await
        .unwrap()
        .unwrap(),
        Installed::Joined
    );
    other.close().await;
}

#[tokio::test]
async fn two_servers_migrating_at_once_both_start() {
    let Some(empty) = testkit::postgres_empty().await else {
        return;
    };
    let others: Vec<Db> = servers(&empty).await;
    let runs: Vec<_> = others
        .iter()
        .map(|db| {
            let db = db.clone();
            tokio::spawn(async move { db.migrate().await })
        })
        .collect();
    for run in runs {
        run.await.unwrap().unwrap();
    }
    assert_eq!(empty.db.count_users().await.unwrap(), 0);
    for db in others {
        db.close().await;
    }
}

/// Four pools on `t`'s database, as four servers would open.
async fn servers(t: &TestDb) -> Vec<Db> {
    let mut dbs = vec![t.db.clone()];
    for _ in 0..3 {
        dbs.push(Db::connect(&t.database).await.unwrap());
    }
    dbs
}

#[tokio::test]
async fn every_method_reports_failure() {
    for t in testkit::all().await {
        let db = &t.db;
        db.close().await;
        let failed = |result: Result<(), DbError>| {
            assert!(matches!(result, Err(DbError::Failed(_))), "{result:?}");
        };
        failed(db.create_sso_pending("a", &pending(NOW), NOW).await);
        failed(db.take_sso_pending("a", NOW).await.map(drop));
        failed(db.delete_expired_sso_pending(NOW).await.map(drop));
        failed(db.rate_attempts("k", NOW).await.map(drop));
        failed(db.record_rate_attempt("k", NOW).await);
        failed(db.clear_rate_attempts("k").await);
        failed(db.delete_rate_attempts_before(NOW).await.map(drop));
        failed(db.blocklist_version().await.map(drop));
        failed(db.install(&admin("ada@example.com")).await.map(drop));
    }
}
