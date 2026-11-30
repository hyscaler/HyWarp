// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit::{self, TestDb};
use crate::{Link, NewLink, NewUser, Role, User};

const NOW: i64 = 1_700_000_000;

fn by(user: &User, at: i64) -> Change {
    Change {
        at,
        by: Some(user.id),
    }
}

async fn user(db: &Db, email: &str) -> User {
    db.create_user(&NewUser {
        email,
        name: "Ada",
        role: Role::Admin,
        password_hash: "hash",
        change: Change { at: NOW, by: None },
        email_verified: true,
    })
    .await
    .unwrap()
}

fn label(test: &TestDb) -> String {
    format!("{:?}", test.db.backend().kind())
}

/// What the redirect sees of the live link with `slug`: its ID, target and
/// whether it is taken down.
async fn target(db: &Db, slug: &str) -> Result<Option<(i64, String, bool)>, DbError> {
    db.link_target(slug)
        .await
        .map(|found| found.map(|t| (t.id, t.target_url, t.taken_down_at.is_some())))
}

/// A link in `user`'s personal workspace.
async fn link(db: &Db, user: &User, slug: &'static str) -> Link {
    let workspace = db.workspaces(user.id).await.unwrap().remove(0);
    db.create_link(&NewLink {
        workspace_id: workspace.id,
        slug,
        target_url: "https://evil.example/x",
        title: "",
        expires_at: None,
        disabled_at: None,
        mobile_only: false,
        tags: &[],
        change: by(user, NOW),
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn blocked_hosts() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        assert_eq!(db.blocked_hosts().await.unwrap(), [], "{which}");

        let evil = db
            .create_blocked_host("evil.example", "phishing", &by(&ada, NOW))
            .await
            .unwrap();
        assert_eq!(
            evil,
            BlockedHost {
                id: evil.id,
                pattern: "evil.example".into(),
                reason: "phishing".into(),
                created_at: NOW,
                updated_at: NOW,
                created_by: Some(ada.id),
                updated_by: Some(ada.id),
                deleted_at: None,
                deleted_by: None,
            },
            "{which}"
        );
        assert_eq!(
            db.create_blocked_host("evil.example", "", &by(&ada, NOW))
                .await,
            Err(DbError::Conflict),
            "{which}"
        );
        let bad = db
            .create_blocked_host("bad.example", "", &by(&ada, NOW + 1))
            .await
            .unwrap();
        // By pattern.
        assert_eq!(
            db.blocked_hosts().await.unwrap(),
            [bad.clone(), evil.clone()],
            "{which}"
        );

        // Removed softly, most recently removed first; the pattern is free.
        assert!(
            db.delete_blocked_host(evil.id, &by(&ada, NOW + 2))
                .await
                .unwrap()
        );
        assert!(
            !db.delete_blocked_host(evil.id, &by(&ada, NOW + 2))
                .await
                .unwrap()
        );
        assert!(
            db.delete_blocked_host(bad.id, &by(&ada, NOW + 3))
                .await
                .unwrap()
        );
        assert_eq!(db.blocked_hosts().await.unwrap(), [], "{which}");
        let deleted = db.deleted_blocked_hosts().await.unwrap();
        let ids: Vec<i64> = deleted.iter().map(|h| h.id).collect();
        assert_eq!(ids, [bad.id, evil.id], "{which}");
        assert_eq!(
            (deleted[1].deleted_at, deleted[1].deleted_by),
            (Some(NOW + 2), Some(ada.id))
        );
        let again = db
            .create_blocked_host("evil.example", "again", &by(&ada, NOW + 4))
            .await
            .unwrap();

        // Restored, unless the pattern is blocked again.
        assert_eq!(
            db.restore_blocked_host(evil.id, &by(&ada, NOW + 5)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert!(
            db.delete_blocked_host(again.id, &by(&ada, NOW + 5))
                .await
                .unwrap()
        );
        let restored = db
            .restore_blocked_host(evil.id, &by(&ada, NOW + 6))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (restored.deleted_at, restored.updated_at, restored.reason),
            (None, NOW + 6, "phishing".into()),
            "{which}"
        );
        assert_eq!(
            db.restore_blocked_host(evil.id, &by(&ada, NOW + 7))
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            db.restore_blocked_host(-1, &by(&ada, NOW)).await.unwrap(),
            None
        );

        let history = db.blocked_host_history(evil.id).await.unwrap();
        let changes: Vec<(&str, i64, Option<i64>)> = history
            .iter()
            .map(|v| (v.change_type.as_str(), v.changed_at, v.changed_by))
            .collect();
        assert_eq!(
            changes,
            [
                ("created", NOW, Some(ada.id)),
                ("deleted", NOW + 2, Some(ada.id)),
                ("restored", NOW + 6, Some(ada.id)),
            ],
            "{which}"
        );
        assert_eq!(history[2].version, 3);
        assert_eq!(
            (history[0].pattern.as_str(), history[0].reason.as_str()),
            ("evil.example", "phishing")
        );
        assert_eq!(db.blocked_host_history(-1).await.unwrap(), []);
    }
}

#[tokio::test]
async fn takedowns() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let go = link(db, &ada, "go").await;
        let other = link(db, &ada, "other").await;
        assert_eq!(
            target(db, "go").await.unwrap(),
            Some((go.id, go.target_url.clone(), false))
        );

        // Only a live link, by its exact slug.
        for slug in ["GO", "nothing"] {
            assert_eq!(
                db.create_takedown(slug, "r", &by(&ada, NOW)).await.unwrap(),
                None,
                "{which} {slug}"
            );
        }
        let down = db
            .create_takedown("go", "phishing", &by(&ada, NOW + 1))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            down,
            Takedown {
                id: down.id,
                link_id: go.id,
                slug: "go".into(),
                target_url: "https://evil.example/x".into(),
                workspace_name: "Personal".into(),
                reason: "phishing".into(),
                created_at: NOW + 1,
                updated_at: NOW + 1,
                created_by: Some(ada.id),
                updated_by: Some(ada.id),
                deleted_at: None,
                deleted_by: None,
            },
            "{which}"
        );
        assert_eq!(
            db.create_takedown("go", "twice", &by(&ada, NOW)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        // The link shows it, and the redirect knows.
        let shown = db.link(go.id).await.unwrap().unwrap();
        assert_eq!(
            (shown.taken_down_at, shown.takedown_reason.as_deref()),
            (Some(NOW + 1), Some("phishing")),
            "{which}"
        );
        assert_eq!(
            target(db, "go").await.unwrap(),
            Some((go.id, go.target_url.clone(), true))
        );
        // Its workspace cannot change or delete it, whatever it checked
        // before: the writes refuse it themselves, and keep no version.
        let versions = db.link_history(go.id).await.unwrap().len();
        let patch = crate::LinkPatch {
            disabled: Some(true),
            ..crate::LinkPatch::default()
        };
        assert_eq!(
            db.update_link(go.id, &patch, &by(&ada, NOW)).await.unwrap(),
            None,
            "{which}"
        );
        assert!(
            !db.delete_link(go.id, &by(&ada, NOW)).await.unwrap(),
            "{which}"
        );
        assert_eq!(
            db.link_history(go.id).await.unwrap().len(),
            versions,
            "{which}"
        );
        let unchanged = db.link(go.id).await.unwrap().unwrap();
        assert_eq!(
            (unchanged.deleted_at, unchanged.disabled_at),
            (None, None),
            "{which}"
        );
        let second = db
            .create_takedown("other", "spam", &by(&ada, NOW + 2))
            .await
            .unwrap()
            .unwrap();
        // Newest first.
        assert_eq!(
            db.takedowns().await.unwrap(),
            [second.clone(), down.clone()],
            "{which}"
        );

        // Lifted softly, most recently lifted first.
        assert!(db.lift_takedown(down.id, &by(&ada, NOW + 3)).await.unwrap());
        assert!(!db.lift_takedown(down.id, &by(&ada, NOW + 3)).await.unwrap());
        assert!(
            db.lift_takedown(second.id, &by(&ada, NOW + 4))
                .await
                .unwrap()
        );
        assert_eq!(db.takedowns().await.unwrap(), [], "{which}");
        let lifted = db.lifted_takedowns().await.unwrap();
        assert_eq!(
            lifted.iter().map(|t| t.id).collect::<Vec<_>>(),
            [second.id, down.id]
        );
        assert_eq!(
            (lifted[1].deleted_at, lifted[1].deleted_by),
            (Some(NOW + 3), Some(ada.id))
        );
        let shown = db.link(go.id).await.unwrap().unwrap();
        assert_eq!((shown.taken_down_at, shown.takedown_reason), (None, None));
        assert_eq!(
            target(db, "go").await.unwrap(),
            Some((go.id, go.target_url.clone(), false))
        );

        // Put back in force, unless the link was taken down again since.
        let again = db
            .create_takedown("go", "again", &by(&ada, NOW + 5))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            db.restore_takedown(down.id, &by(&ada, NOW + 6)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert!(
            db.lift_takedown(again.id, &by(&ada, NOW + 6))
                .await
                .unwrap()
        );
        let restored = db
            .restore_takedown(down.id, &by(&ada, NOW + 7))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                restored.deleted_at,
                restored.updated_at,
                restored.reason.as_str()
            ),
            (None, NOW + 7, "phishing"),
            "{which}"
        );
        assert_eq!(
            db.restore_takedown(down.id, &by(&ada, NOW)).await.unwrap(),
            None
        );
        assert_eq!(db.restore_takedown(-1, &by(&ada, NOW)).await.unwrap(), None);
        assert_eq!(
            target(db, "go").await.unwrap().map(|(_, _, down)| down),
            Some(true)
        );

        let history = db.takedown_history(down.id).await.unwrap();
        let changes: Vec<(&str, i64)> = history
            .iter()
            .map(|v| (v.change_type.as_str(), v.changed_at))
            .collect();
        assert_eq!(
            changes,
            [
                ("created", NOW + 1),
                ("lifted", NOW + 3),
                ("restored", NOW + 7)
            ],
            "{which}"
        );
        assert_eq!(
            (
                history[2].version,
                history[2].link_id,
                history[2].changed_by
            ),
            (3, go.id, Some(ada.id))
        );
        assert_eq!(
            (
                history[0].slug.as_str(),
                history[0].target_url.as_str(),
                history[0].reason.as_str()
            ),
            ("go", "https://evil.example/x", "phishing")
        );
        assert_eq!(db.takedown_history(-1).await.unwrap(), []);

        // A deleted link cannot be taken down.
        assert!(db.delete_link(other.id, &by(&ada, NOW)).await.unwrap());
        assert_eq!(
            db.create_takedown("other", "r", &by(&ada, NOW))
                .await
                .unwrap(),
            None
        );
        // Nor restored while a takedown is in force on it.
        db.restore_takedown(second.id, &by(&ada, NOW))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            db.restore_link(other.id, &by(&ada, NOW)).await.unwrap(),
            None,
            "{which}"
        );
        assert!(
            db.link(other.id)
                .await
                .unwrap()
                .unwrap()
                .deleted_at
                .is_some()
        );
        assert!(db.lift_takedown(second.id, &by(&ada, NOW)).await.unwrap());
        assert!(
            db.restore_link(other.id, &by(&ada, NOW))
                .await
                .unwrap()
                .is_some(),
            "{which}"
        );
    }
}

/// A link in a deleted organization cannot be taken down, so its target
/// and workspace name stay hidden from a site admin.
#[tokio::test]
async fn no_takedown_in_a_deleted_workspace() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let acme = db
            .create_organization(
                &crate::NewOrganization {
                    name: "Acme",
                    slug: "acme",
                },
                ada.id,
                &by(&ada, NOW),
            )
            .await
            .unwrap();
        db.create_link(&NewLink {
            workspace_id: acme.id,
            slug: "go",
            target_url: "https://evil.example/x",
            title: "",
            expires_at: None,
            disabled_at: None,
            mobile_only: false,
            tags: &[],
            change: by(&ada, NOW),
        })
        .await
        .unwrap();
        assert!(
            db.delete_organization(acme.id, &by(&ada, NOW))
                .await
                .unwrap()
        );
        assert_eq!(
            db.create_takedown("go", "r", &by(&ada, NOW)).await.unwrap(),
            None,
            "{which}"
        );
        assert_eq!(db.takedowns().await.unwrap(), [], "{which}");
    }
}

#[tokio::test]
async fn every_method_reports_failure() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    let ada = user(db, "ada@example.com").await;
    db.close().await;
    let failed = |result: Result<(), DbError>| {
        assert!(matches!(result, Err(DbError::Failed(_))), "{result:?}");
    };
    let change = by(&ada, NOW);
    failed(db.blocked_hosts().await.map(drop));
    failed(db.deleted_blocked_hosts().await.map(drop));
    failed(
        db.create_blocked_host("a.example", "", &change)
            .await
            .map(drop),
    );
    failed(db.delete_blocked_host(1, &change).await.map(drop));
    failed(db.restore_blocked_host(1, &change).await.map(drop));
    failed(db.blocked_host_history(1).await.map(drop));
    failed(db.takedowns().await.map(drop));
    failed(db.lifted_takedowns().await.map(drop));
    failed(db.create_takedown("a", "r", &change).await.map(drop));
    failed(db.lift_takedown(1, &change).await.map(drop));
    failed(db.restore_takedown(1, &change).await.map(drop));
    failed(db.takedown_history(1).await.map(drop));
}

/// A trigger that makes `event` fail.
fn fault(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
}

/// Each step of each blocked host write can fail; the write then fails as
/// a whole and changes nothing.
#[tokio::test]
async fn blocked_host_writes_fail_as_a_whole() {
    let poison = "CREATE TRIGGER f AFTER INSERT ON blocked_hosts BEGIN \
                  UPDATE blocked_hosts SET created_at = 'poison' WHERE id = NEW.id; END";
    // 0 create, 1 delete, 2 restore.
    let steps: [(&str, &'static str, &[usize]); 5] = [
        ("insert", fault("BEFORE INSERT ON blocked_hosts"), &[0]),
        ("read back", poison, &[0]),
        (
            "version",
            fault("BEFORE INSERT ON blocked_hosts_history"),
            &[0, 1, 2],
        ),
        (
            "delete",
            fault("BEFORE UPDATE OF deleted_at ON blocked_hosts WHEN NEW.deleted_at IS NOT NULL"),
            &[1],
        ),
        (
            "restore",
            fault("BEFORE UPDATE OF deleted_at ON blocked_hosts WHEN NEW.deleted_at IS NULL"),
            &[2],
        ),
    ];
    for (step, trigger, failing) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let change = by(&ada, NOW);
        let live = db
            .create_blocked_host("live.example", "", &change)
            .await
            .unwrap();
        let gone = db
            .create_blocked_host("gone.example", "", &change)
            .await
            .unwrap();
        assert!(db.delete_blocked_host(gone.id, &change).await.unwrap());
        db.execute_raw_for_tests(trigger).await;
        let results = [
            db.create_blocked_host("new.example", "", &change)
                .await
                .map(drop),
            db.delete_blocked_host(live.id, &change).await.map(drop),
            db.restore_blocked_host(gone.id, &change).await.map(drop),
        ];
        let failed: Vec<usize> = (0..3).filter(|n| results[*n].is_err()).collect();
        assert_eq!(failed, failing, "{step}: {results:?}");
        db.execute_raw_for_tests("DROP TRIGGER f").await;
        let patterns: Vec<String> = db
            .blocked_hosts()
            .await
            .unwrap()
            .into_iter()
            .map(|h| h.pattern)
            .collect();
        // In force afterwards, by pattern: each write that failed left
        // things as they were.
        let mut expected = Vec::new();
        if !failing.contains(&2) {
            expected.push("gone.example");
        }
        if failing.contains(&1) {
            expected.push("live.example");
        }
        if !failing.contains(&0) {
            expected.push("new.example");
        }
        assert_eq!(patterns, expected, "{step}");
    }
}

/// Each step of each takedown write can fail; the write then fails as a
/// whole and changes nothing.
#[tokio::test]
async fn takedown_writes_fail_as_a_whole() {
    let poison = "CREATE TRIGGER f AFTER INSERT ON link_takedowns BEGIN \
                  UPDATE link_takedowns SET created_at = 'poison' WHERE id = NEW.id; END";
    // 0 create, 1 lift, 2 restore.
    let steps: [(&str, &'static str, &[usize]); 5] = [
        ("insert", fault("BEFORE INSERT ON link_takedowns"), &[0]),
        ("read back", poison, &[0]),
        (
            "version",
            fault("BEFORE INSERT ON link_takedowns_history"),
            &[0, 1, 2],
        ),
        (
            "lift",
            fault("BEFORE UPDATE OF deleted_at ON link_takedowns WHEN NEW.deleted_at IS NOT NULL"),
            &[1],
        ),
        (
            "restore",
            fault("BEFORE UPDATE OF deleted_at ON link_takedowns WHEN NEW.deleted_at IS NULL"),
            &[2],
        ),
    ];
    for (step, trigger, failing) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let change = by(&ada, NOW);
        for slug in ["live", "gone", "new"] {
            link(db, &ada, slug).await;
        }
        let live = db
            .create_takedown("live", "r", &change)
            .await
            .unwrap()
            .unwrap();
        let gone = db
            .create_takedown("gone", "r", &change)
            .await
            .unwrap()
            .unwrap();
        assert!(db.lift_takedown(gone.id, &change).await.unwrap());
        db.execute_raw_for_tests(trigger).await;
        let results = [
            db.create_takedown("new", "r", &change).await.map(drop),
            db.lift_takedown(live.id, &change).await.map(drop),
            db.restore_takedown(gone.id, &change).await.map(drop),
        ];
        let failed: Vec<usize> = (0..3).filter(|n| results[*n].is_err()).collect();
        assert_eq!(failed, failing, "{step}: {results:?}");
        db.execute_raw_for_tests("DROP TRIGGER f").await;
        let down = |slug: &'static str| async move {
            target(db, slug).await.unwrap().map(|(_, _, down)| down)
        };
        assert_eq!(down("new").await, Some(!failing.contains(&0)), "{step}");
        assert_eq!(down("live").await, Some(failing.contains(&1)), "{step}");
        assert_eq!(down("gone").await, Some(!failing.contains(&2)), "{step}");
    }
}
