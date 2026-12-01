// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit::{self, TestDb};
use crate::{LinkDefaults, NewOrganization, NewUser, Role, User, Workspace};

const NOW: i64 = 1_700_000_000;

fn by(user: &User, at: i64) -> Change {
    Change {
        at,
        by: Some(user.id),
    }
}

fn label(test: &TestDb) -> String {
    format!("{:?}", test.db.backend().kind())
}

async fn user(db: &Db, email: &str) -> User {
    db.create_user(&NewUser {
        email,
        name: "Test",
        role: Role::Member,
        password_hash: "hash",
        change: Change { at: NOW, by: None },
        email_verified: true,
    })
    .await
    .unwrap()
}

async fn organization(db: &Db, owner: &User, slug: &str) -> Workspace {
    db.create_organization(
        &NewOrganization { name: slug, slug },
        owner.id,
        &by(owner, NOW),
    )
    .await
    .unwrap()
}

fn new_token<'a>(
    workspace_id: i64,
    hash: &'a str,
    role: WorkspaceRole,
    expires_at: Option<i64>,
    change: Change,
) -> NewOrganizationToken<'a> {
    NewOrganizationToken {
        workspace_id,
        name: "Deploy",
        role,
        token_hash: hash,
        prefix: "hywarp-org_abc",
        expires_at,
        change,
    }
}

/// The versions of every token of a SQLite database, as `(change, role)`,
/// oldest first.
async fn versions(db: &Db) -> Vec<(String, String)> {
    let rows = db
        .text_for_tests(
            "SELECT COALESCE(group_concat(change_type || ':' || role, ','), '') \
             FROM (SELECT * FROM organization_tokens_history ORDER BY token_id, version) h",
        )
        .await;
    rows.unwrap_or_default()
        .split(',')
        .filter(|row| !row.is_empty())
        .map(|row| {
            let mut parts = row.split(':');
            let change = parts.next().unwrap().to_string();
            let role = parts.next().unwrap().to_string();
            (change, role)
        })
        .collect()
}

#[tokio::test]
async fn tokens_act_in_one_live_organization() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let acme = organization(db, &ada, "acme").await;
        let other = organization(db, &ada, "other").await;
        let made = db
            .create_organization_token(&new_token(
                acme.id,
                "h1",
                WorkspaceRole::Member,
                None,
                by(&ada, NOW),
            ))
            .await
            .unwrap();
        assert_eq!(
            made,
            OrganizationToken {
                id: made.id,
                workspace_id: acme.id,
                name: "Deploy".into(),
                role: WorkspaceRole::Member,
                prefix: "hywarp-org_abc".into(),
                created_at: NOW,
                created_by: Some(ada.id),
                last_used_at: None,
                expires_at: None,
            },
            "{which}"
        );
        let expiring = db
            .create_organization_token(&new_token(
                acme.id,
                "h2",
                WorkspaceRole::Viewer,
                Some(NOW + 10),
                by(&ada, NOW),
            ))
            .await
            .unwrap();
        db.create_organization_token(&new_token(
            other.id,
            "h3",
            WorkspaceRole::Admin,
            None,
            by(&ada, NOW),
        ))
        .await
        .unwrap();
        // A hash is unique.
        assert!(
            db.create_organization_token(&new_token(
                other.id,
                "h3",
                WorkspaceRole::Admin,
                None,
                by(&ada, NOW),
            ))
            .await
            .is_err(),
            "{which}"
        );
        let listed = db.organization_tokens(acme.id).await.unwrap();
        let ids: Vec<i64> = listed.iter().map(|token| token.id).collect();
        assert_eq!(ids, [expiring.id, made.id], "{which}");
        assert_eq!(
            db.organization_token("h1", NOW).await.unwrap(),
            Some(made.clone())
        );
        assert_eq!(db.organization_token("none", NOW).await.unwrap(), None);
        // Expired at its time.
        assert!(
            db.organization_token("h2", NOW + 9)
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(db.organization_token("h2", NOW + 10).await.unwrap(), None);
        db.touch_organization_token(made.id, NOW + 5).await.unwrap();
        let used = db.organization_token("h1", NOW + 5).await.unwrap().unwrap();
        assert_eq!(used.last_used_at, Some(NOW + 5), "{which}");
        // Deleting the organization stops its tokens; restoring it starts
        // them again.
        assert!(
            db.delete_organization(acme.id, &by(&ada, NOW + 6))
                .await
                .unwrap()
        );
        assert_eq!(db.organization_token("h1", NOW + 6).await.unwrap(), None);
        assert!(
            db.restore_organization(acme.id, &by(&ada, NOW + 7))
                .await
                .unwrap()
        );
        assert!(
            db.organization_token("h1", NOW + 7)
                .await
                .unwrap()
                .is_some()
        );
        // Revoking takes another organization's ID into account, and is
        // done once.
        assert_eq!(
            db.revoke_organization_token(other.id, made.id, &by(&ada, NOW + 8))
                .await
                .unwrap(),
            None,
            "{which}"
        );
        let revoked = db
            .revoke_organization_token(acme.id, made.id, &by(&ada, NOW + 8))
            .await
            .unwrap();
        assert_eq!(revoked.map(|token| token.name), Some("Deploy".into()));
        assert_eq!(
            db.revoke_organization_token(acme.id, made.id, &by(&ada, NOW + 9))
                .await
                .unwrap(),
            None,
            "{which}"
        );
        assert_eq!(db.organization_token("h1", NOW + 8).await.unwrap(), None);
        let ids: Vec<i64> = db
            .organization_tokens(acme.id)
            .await
            .unwrap()
            .iter()
            .map(|token| token.id)
            .collect();
        assert_eq!(ids, [expiring.id], "{which}");
        assert_eq!(
            db.text_for_tests(
                "SELECT CAST(deleted_by AS TEXT) || ':' || CAST(deleted_at AS TEXT) \
                 FROM organization_tokens WHERE token_hash = 'h1'"
            )
            .await,
            Some(format!("{}:{}", ada.id, NOW + 8)),
            "{which}"
        );
    }
}

#[tokio::test]
async fn every_change_keeps_a_version_without_the_hash() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    let ada = user(db, "ada@example.com").await;
    let acme = organization(db, &ada, "acme").await;
    let made = db
        .create_organization_token(&new_token(
            acme.id,
            "secret-hash",
            WorkspaceRole::Admin,
            None,
            by(&ada, NOW),
        ))
        .await
        .unwrap();
    db.revoke_organization_token(acme.id, made.id, &by(&ada, NOW + 1))
        .await
        .unwrap();
    assert_eq!(
        versions(db).await,
        [
            ("created".to_string(), "admin".to_string()),
            ("revoked".to_string(), "admin".to_string()),
        ]
    );
    assert_eq!(
        db.text_for_tests(
            "SELECT CAST(COUNT(*) AS TEXT) FROM organization_tokens_history h \
             JOIN organization_tokens t ON t.id = h.token_id \
             WHERE h.changed_by IS NOT NULL AND h.workspace_id = t.workspace_id"
        )
        .await,
        Some("2".into())
    );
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
    let new = new_token(1, "h", WorkspaceRole::Member, None, change);
    failed(db.create_organization_token(&new).await.map(drop));
    failed(db.organization_tokens(1).await.map(drop));
    failed(db.revoke_organization_token(1, 1, &change).await.map(drop));
    failed(db.organization_token("h", NOW).await.map(drop));
    failed(db.touch_organization_token(1, NOW).await);
    failed(db.link_defaults(1).await.map(drop));
    let defaults = LinkDefaults::default();
    failed(db.set_link_defaults(1, &defaults, &change).await.map(drop));
}

/// A trigger that makes `event` fail.
fn fault(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
}

/// Each step of each write can fail; the write then fails as a whole.
#[tokio::test]
async fn token_writes_fail_as_a_whole() {
    // The step, its trigger, and which write it fails: 0 creates, 1
    // revokes.
    let steps: [(&str, &'static str, usize); 6] = [
        ("insert", fault("BEFORE INSERT ON organization_tokens"), 0),
        (
            "read back",
            "CREATE TRIGGER f AFTER INSERT ON organization_tokens WHEN NEW.token_hash = 'new' \
             BEGIN UPDATE organization_tokens SET created_at = 'poison' WHERE id = NEW.id; END",
            0,
        ),
        (
            "version",
            fault("BEFORE INSERT ON organization_tokens_history WHEN NEW.change_type = 'created'"),
            0,
        ),
        (
            "revoked version",
            fault("BEFORE INSERT ON organization_tokens_history WHEN NEW.change_type = 'revoked'"),
            1,
        ),
        (
            "revoke",
            fault("BEFORE UPDATE OF deleted_at ON organization_tokens"),
            1,
        ),
        (
            "look up",
            "CREATE TRIGGER f AFTER INSERT ON organization_tokens WHEN NEW.token_hash = 'new' \
             BEGIN UPDATE organization_tokens SET created_at = 'poison' \
             WHERE token_hash = 'old'; END",
            1,
        ),
    ];
    for (step, trigger, failing) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let acme = organization(db, &ada, "acme").await;
        let change = by(&ada, NOW);
        let old = db
            .create_organization_token(&new_token(
                acme.id,
                "old",
                WorkspaceRole::Member,
                None,
                change,
            ))
            .await
            .unwrap();
        db.execute_raw_for_tests(trigger).await;
        let created = db
            .create_organization_token(&new_token(
                acme.id,
                "new",
                WorkspaceRole::Member,
                None,
                change,
            ))
            .await;
        let revoked = db.revoke_organization_token(acme.id, old.id, &change).await;
        assert_eq!(
            [created.is_ok(), revoked.is_ok()],
            [failing != 0, failing != 1],
            "{step}: {created:?} {revoked:?}"
        );
        db.execute_raw_for_tests("DROP TRIGGER f").await;
        db.execute_raw_for_tests(
            "UPDATE organization_tokens SET created_at = 1 WHERE created_at = 'poison'",
        )
        .await;
        // The write that failed left nothing behind.
        let made = db.organization_token("new", NOW).await.unwrap().is_some();
        let kept = db.organization_token("old", NOW).await.unwrap().is_some();
        assert_eq!([made, kept], [failing != 0, failing == 1], "{step}");
        let expected = 1 + usize::from(made) + usize::from(!kept);
        assert_eq!(versions(db).await.len(), expected, "{step}");
    }
}

#[tokio::test]
async fn link_defaults_are_kept_per_organization() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let acme = organization(db, &ada, "acme").await;
        assert_eq!(acme.link_defaults, Some(LinkDefaults::default()));
        let personal = db.workspaces(ada.id).await.unwrap()[0].clone();
        assert_eq!(personal.link_defaults, None, "{which}");
        assert_eq!(
            db.link_defaults(personal.id).await.unwrap(),
            Some(LinkDefaults::default())
        );
        let chosen = LinkDefaults {
            expiry_days: Some(30),
            mobile_only: true,
            members_custom_slugs: false,
        };
        assert!(
            db.set_link_defaults(acme.id, &chosen, &by(&ada, NOW + 1))
                .await
                .unwrap()
        );
        assert_eq!(db.link_defaults(acme.id).await.unwrap(), Some(chosen));
        let seen = db.workspace(acme.id, ada.id).await.unwrap().unwrap();
        assert_eq!(seen.link_defaults, Some(chosen), "{which}");
        let history = db.workspace_history(acme.id).await.unwrap();
        let last = history.last().unwrap();
        assert_eq!(
            (
                last.change_type.as_str(),
                last.changed_by,
                last.default_expiry_days,
                last.default_mobile_only.0,
                last.members_custom_slugs.0
            ),
            ("updated", Some(ada.id), Some(30), true, false),
            "{which}"
        );
        assert!(!history[0].default_mobile_only.0, "{which}");
        assert!(history[0].members_custom_slugs.0, "{which}");
        // A personal workspace has none to set, and gets no version.
        assert!(
            !db.set_link_defaults(personal.id, &chosen, &by(&ada, NOW + 2))
                .await
                .unwrap()
        );
        assert_eq!(db.workspace_history(personal.id).await.unwrap().len(), 1);
        // A deleted organization has none either.
        assert!(
            db.delete_organization(acme.id, &by(&ada, NOW + 3))
                .await
                .unwrap()
        );
        assert_eq!(db.link_defaults(acme.id).await.unwrap(), None, "{which}");
        assert!(
            !db.set_link_defaults(acme.id, &chosen, &by(&ada, NOW + 4))
                .await
                .unwrap()
        );
        let deleted = db.deleted_organizations(ada.id).await.unwrap();
        assert_eq!(deleted[0].workspace.link_defaults, Some(chosen), "{which}");
    }
}

#[tokio::test]
async fn link_default_writes_fail_as_a_whole() {
    let steps: [(&str, &'static str); 2] = [
        (
            "update",
            fault("BEFORE UPDATE OF default_mobile_only ON workspaces"),
        ),
        ("version", fault("BEFORE INSERT ON workspaces_history")),
    ];
    for (step, trigger) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let acme = organization(db, &ada, "acme").await;
        db.execute_raw_for_tests(trigger).await;
        let chosen = LinkDefaults {
            expiry_days: Some(3),
            ..LinkDefaults::default()
        };
        assert!(
            db.set_link_defaults(acme.id, &chosen, &by(&ada, NOW))
                .await
                .is_err(),
            "{step}"
        );
        assert_eq!(
            db.link_defaults(acme.id).await.unwrap(),
            Some(LinkDefaults::default()),
            "{step}"
        );
    }
}
