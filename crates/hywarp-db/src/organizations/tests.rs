// SPDX-License-Identifier: AGPL-3.0-or-later

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::testkit::{self, TestDb};
use crate::{NewUser, Role, User};

const NOW: i64 = 1_700_000_000;
const WEEK: i64 = 7 * 86_400;

/// Makes every test invitation's token hash different.
static HASHES: AtomicUsize = AtomicUsize::new(0);

fn by(user: &User, at: i64) -> Change {
    Change {
        at,
        by: Some(user.id),
    }
}

fn new_user(email: &str) -> NewUser<'_> {
    NewUser {
        email,
        name: "Test",
        role: Role::Member,
        password_hash: "hash",
        change: Change { at: NOW, by: None },
        email_verified: true,
    }
}

async fn user(db: &Db, email: &str) -> User {
    db.create_user(&new_user(email)).await.unwrap()
}

fn label(test: &TestDb) -> String {
    format!("{:?}", test.db.backend().kind())
}

fn org<'a>(name: &'a str, slug: &'a str) -> NewOrganization<'a> {
    NewOrganization { name, slug }
}

async fn invite(
    db: &Db,
    workspace_id: i64,
    email: &str,
    role: WorkspaceRole,
    inviter: &User,
) -> Invitation {
    db.create_invitation(&NewInvitation {
        workspace_id,
        email,
        role,
        token_hash: &format!("hash-{}", HASHES.fetch_add(1, Ordering::SeqCst)),
        expires_at: NOW + WEEK,
        change: by(inviter, NOW),
    })
    .await
    .unwrap()
}

/// `user` joins through a new invitation in `role`.
async fn join(db: &Db, workspace_id: i64, user: &User, role: WorkspaceRole, inviter: &User) {
    let invitation = invite(db, workspace_id, &user.email, role, inviter).await;
    assert!(
        db.accept_invitation(&invitation, user.id, &by(user, NOW + 1))
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn organizations() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        assert!(!db.organization_slug_taken("acme").await.unwrap());
        let acme = db
            .create_organization(&org("Acme", "acme"), ada.id, &by(&ada, NOW))
            .await
            .unwrap();
        assert_eq!(
            acme,
            Workspace {
                id: acme.id,
                kind: WorkspaceKind::Organization,
                name: "Acme".into(),
                slug: Some("acme".into()),
                role: WorkspaceRole::Owner,
                created_at: NOW,
            },
            "{which}"
        );
        assert!(db.organization_slug_taken("acme").await.unwrap());
        assert_eq!(
            db.workspace(acme.id, ada.id).await.unwrap(),
            Some(acme.clone())
        );
        assert_eq!(
            db.workspace(acme.id, bob.id).await.unwrap(),
            None,
            "{which}"
        );
        assert_eq!(
            db.workspaces(ada.id).await.unwrap().len(),
            2,
            "{which}: personal and acme"
        );
        let taken = db
            .create_organization(&org("Other", "acme"), bob.id, &by(&bob, NOW))
            .await;
        assert_eq!(taken, Err(DbError::Conflict), "{which}");
        let beta = db
            .create_organization(&org("Beta", "beta"), bob.id, &by(&bob, NOW))
            .await
            .unwrap();

        // Renaming, and a slug another workspace has.
        let rename = OrganizationPatch {
            name: Some("Acme Inc"),
            slug: None,
        };
        assert!(
            db.update_organization(acme.id, &rename, &by(&ada, NOW + 1))
                .await
                .unwrap()
        );
        let moved = OrganizationPatch {
            name: None,
            slug: Some("acme-inc"),
        };
        assert!(
            db.update_organization(acme.id, &moved, &by(&ada, NOW + 2))
                .await
                .unwrap()
        );
        let found = db.workspace(acme.id, ada.id).await.unwrap().unwrap();
        assert_eq!(
            (found.name.as_str(), found.slug.as_deref()),
            ("Acme Inc", Some("acme-inc"))
        );
        let clash = OrganizationPatch {
            name: None,
            slug: Some("beta"),
        };
        assert_eq!(
            db.update_organization(acme.id, &clash, &by(&ada, NOW + 3))
                .await,
            Err(DbError::Conflict),
            "{which}"
        );
        // A personal workspace is no organization.
        let personal = db.workspaces(ada.id).await.unwrap().remove(0);
        assert!(
            !db.update_organization(personal.id, &rename, &by(&ada, NOW))
                .await
                .unwrap()
        );
        assert!(
            !db.delete_organization(personal.id, &by(&ada, NOW))
                .await
                .unwrap()
        );

        // Deleting frees the slug; restoring takes it back unless taken.
        assert!(
            db.delete_organization(acme.id, &by(&ada, NOW + 4))
                .await
                .unwrap()
        );
        assert!(
            !db.delete_organization(acme.id, &by(&ada, NOW + 5))
                .await
                .unwrap()
        );
        assert_eq!(
            db.workspace(acme.id, ada.id).await.unwrap(),
            None,
            "{which}"
        );
        assert_eq!(db.workspace_role(acme.id, ada.id).await.unwrap(), None);
        assert!(!db.organization_slug_taken("acme-inc").await.unwrap());
        let deleted = db.deleted_organizations(ada.id).await.unwrap();
        assert_eq!(deleted.len(), 1, "{which}");
        assert_eq!(deleted[0].workspace.id, acme.id);
        assert_eq!(deleted[0].workspace.role, WorkspaceRole::Owner);
        assert_eq!(
            (deleted[0].deleted_at, deleted[0].deleted_by),
            (NOW + 4, Some(ada.id))
        );
        assert!(db.deleted_organizations(bob.id).await.unwrap().is_empty());
        let squatter = db
            .create_organization(&org("Squat", "acme-inc"), bob.id, &by(&bob, NOW))
            .await
            .unwrap();
        assert_eq!(
            db.restore_organization(acme.id, &by(&ada, NOW + 6)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert!(
            db.delete_organization(squatter.id, &by(&bob, NOW))
                .await
                .unwrap()
        );
        assert!(
            db.restore_organization(acme.id, &by(&ada, NOW + 7))
                .await
                .unwrap()
        );
        assert!(
            !db.restore_organization(acme.id, &by(&ada, NOW + 8))
                .await
                .unwrap()
        );
        assert!(db.workspace(acme.id, ada.id).await.unwrap().is_some());

        let history = db.workspace_history(acme.id).await.unwrap();
        let changes: Vec<(&str, &str, Option<&str>, Option<i64>)> = history
            .iter()
            .map(|v| {
                (
                    v.change_type.as_str(),
                    v.name.as_str(),
                    v.slug.as_deref(),
                    v.changed_by,
                )
            })
            .collect();
        let me = Some(ada.id);
        assert_eq!(
            changes,
            [
                ("created", "Acme", Some("acme"), me),
                ("updated", "Acme Inc", Some("acme"), me),
                ("updated", "Acme Inc", Some("acme-inc"), me),
                ("deleted", "Acme Inc", Some("acme-inc"), me),
                ("restored", "Acme Inc", Some("acme-inc"), me),
            ],
            "{which}"
        );
        assert_eq!(
            history.iter().map(|v| v.version).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5]
        );
        assert_eq!(history[4].changed_at, NOW + 7);
        // Personal workspaces keep their versions too.
        let first = db.workspace_history(personal.id).await.unwrap();
        assert_eq!(first.len(), 1, "{which}");
        assert_eq!(
            (first[0].change_type.as_str(), first[0].slug.as_deref()),
            ("created", None)
        );
        assert!(db.workspace_history(beta.id).await.unwrap().len() == 1);
    }
}

#[tokio::test]
async fn members() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let cy = user(db, "cy@example.com").await;
        let acme = db
            .create_organization(&org("Acme", "acme"), ada.id, &by(&ada, NOW))
            .await
            .unwrap();
        join(db, acme.id, &bob, WorkspaceRole::Viewer, &ada).await;
        join(db, acme.id, &cy, WorkspaceRole::Admin, &ada).await;
        let roles: Vec<(i64, WorkspaceRole)> = db
            .members(acme.id)
            .await
            .unwrap()
            .iter()
            .map(|m| (m.user_id, m.role))
            .collect();
        assert_eq!(
            roles,
            [
                (ada.id, WorkspaceRole::Owner),
                (cy.id, WorkspaceRole::Admin),
                (bob.id, WorkspaceRole::Viewer),
            ],
            "{which}"
        );
        let member = db.member(acme.id, bob.id).await.unwrap().unwrap();
        assert_eq!(
            member,
            Member {
                user_id: bob.id,
                email: "bob@example.com".into(),
                name: "Test".into(),
                role: WorkspaceRole::Viewer,
                created_at: NOW + 1,
                updated_at: NOW + 1,
                created_by: Some(bob.id),
                updated_by: Some(bob.id),
            },
            "{which}"
        );
        assert_eq!(db.member(acme.id, -1).await.unwrap(), None);

        // Roles change; the last Owner keeps theirs.
        assert!(
            db.set_member_role(acme.id, bob.id, WorkspaceRole::Member, &by(&cy, NOW + 2))
                .await
                .unwrap()
        );
        assert_eq!(
            db.workspace_role(acme.id, bob.id).await.unwrap(),
            Some(WorkspaceRole::Member)
        );
        assert!(
            !db.set_member_role(acme.id, ada.id, WorkspaceRole::Admin, &by(&ada, NOW + 3))
                .await
                .unwrap(),
            "{which}"
        );
        assert!(
            db.set_member_role(acme.id, ada.id, WorkspaceRole::Owner, &by(&ada, NOW + 3))
                .await
                .unwrap()
        );
        assert!(
            !db.set_member_role(acme.id, -1, WorkspaceRole::Viewer, &by(&ada, NOW))
                .await
                .unwrap()
        );
        assert!(
            !db.remove_member(acme.id, ada.id, &by(&ada, NOW + 4))
                .await
                .unwrap(),
            "{which}"
        );
        // With a second Owner, the first can step down.
        assert!(
            db.set_member_role(acme.id, cy.id, WorkspaceRole::Owner, &by(&ada, NOW + 4))
                .await
                .unwrap()
        );
        assert!(
            db.set_member_role(acme.id, ada.id, WorkspaceRole::Admin, &by(&ada, NOW + 5))
                .await
                .unwrap()
        );
        // An Owner whose account is deleted no longer counts.
        assert!(
            db.set_member_role(acme.id, ada.id, WorkspaceRole::Owner, &by(&ada, NOW + 6))
                .await
                .unwrap()
        );
        assert!(
            db.delete_user(cy.id, &by(&ada, NOW + 6))
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            !db.remove_member(acme.id, ada.id, &by(&ada, NOW + 7))
                .await
                .unwrap(),
            "{which}"
        );
        assert_eq!(db.members(acme.id).await.unwrap().len(), 2, "{which}");

        // Removal is soft, and a removed member can be invited again.
        assert!(
            db.remove_member(acme.id, bob.id, &by(&ada, NOW + 8))
                .await
                .unwrap()
        );
        assert!(
            !db.remove_member(acme.id, bob.id, &by(&ada, NOW + 9))
                .await
                .unwrap()
        );
        assert_eq!(
            db.workspace_role(acme.id, bob.id).await.unwrap(),
            None,
            "{which}"
        );
        assert_eq!(db.workspaces(bob.id).await.unwrap().len(), 1, "{which}");
        join(db, acme.id, &bob, WorkspaceRole::Member, &ada).await;
        assert_eq!(
            db.workspace_role(acme.id, bob.id).await.unwrap(),
            Some(WorkspaceRole::Member)
        );

        let history: Vec<(i64, String, String, Option<i64>)> = db
            .member_history(acme.id)
            .await
            .unwrap()
            .into_iter()
            .map(|v| (v.user_id, v.change_type, v.role, v.changed_by))
            .collect();
        let row = |u: &User, change: &str, role: &str, actor: &User| {
            (u.id, change.to_string(), role.to_string(), Some(actor.id))
        };
        assert_eq!(
            history,
            [
                row(&ada, "created", "owner", &ada),
                row(&bob, "created", "viewer", &bob),
                row(&cy, "created", "admin", &cy),
                row(&bob, "updated", "member", &cy),
                row(&ada, "updated", "owner", &ada),
                row(&cy, "updated", "owner", &ada),
                row(&ada, "updated", "admin", &ada),
                row(&ada, "updated", "owner", &ada),
                row(&bob, "deleted", "member", &ada),
                row(&bob, "created", "member", &bob),
            ],
            "{which}"
        );
        let versions: Vec<i64> = db
            .member_history(acme.id)
            .await
            .unwrap()
            .iter()
            .filter(|v| v.user_id == ada.id)
            .map(|v| v.version)
            .collect();
        assert_eq!(versions, [1, 2, 3, 4], "{which}");
    }
}

#[tokio::test]
async fn invitations() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let acme = db
            .create_organization(&org("Acme", "acme"), ada.id, &by(&ada, NOW))
            .await
            .unwrap();
        assert!(!db.invited(acme.id, "bob@example.com", NOW).await.unwrap());
        let sent = db
            .create_invitation(&NewInvitation {
                workspace_id: acme.id,
                email: " Bob@Example.com ",
                role: WorkspaceRole::Admin,
                token_hash: "h1",
                expires_at: NOW + WEEK,
                change: by(&ada, NOW),
            })
            .await
            .unwrap();
        assert_eq!(
            sent,
            Invitation {
                id: sent.id,
                workspace_id: acme.id,
                workspace_name: "Acme".into(),
                workspace_slug: Some("acme".into()),
                email: "bob@example.com".into(),
                role: WorkspaceRole::Admin,
                created_at: NOW,
                created_by: Some(ada.id),
                expires_at: NOW + WEEK,
                accepted_at: None,
            },
            "{which}"
        );
        assert!(sent.is_pending(NOW + WEEK - 1));
        assert!(!sent.is_pending(NOW + WEEK));
        assert!(db.invited(acme.id, "BOB@example.com", NOW).await.unwrap());
        assert!(
            !db.invited(acme.id, "bob@example.com", NOW + WEEK)
                .await
                .unwrap()
        );
        assert_eq!(
            db.invitations(acme.id).await.unwrap(),
            std::slice::from_ref(&sent)
        );
        assert_eq!(db.invitation(sent.id).await.unwrap(), Some(sent.clone()));
        assert_eq!(
            db.invitation_by_token("h1").await.unwrap(),
            Some(sent.clone())
        );
        assert_eq!(db.invitation_by_token("nope").await.unwrap(), None);
        let duplicate = db
            .create_invitation(&NewInvitation {
                workspace_id: acme.id,
                email: "x@example.com",
                role: WorkspaceRole::Viewer,
                token_hash: "h1",
                expires_at: NOW,
                change: by(&ada, NOW),
            })
            .await;
        assert_eq!(duplicate, Err(DbError::Conflict), "{which}");

        // Bound to the email, and unusable once expired.
        assert!(
            !db.accept_invitation(&sent, ada.id, &by(&ada, NOW))
                .await
                .unwrap(),
            "{which}"
        );
        assert!(
            !db.accept_invitation(&sent, bob.id, &by(&bob, NOW + WEEK))
                .await
                .unwrap(),
            "{which}"
        );
        assert!(
            db.accept_invitation(&sent, bob.id, &by(&bob, NOW + 1))
                .await
                .unwrap()
        );
        assert_eq!(
            db.workspace_role(acme.id, bob.id).await.unwrap(),
            Some(WorkspaceRole::Admin)
        );
        // Used once.
        assert!(
            !db.accept_invitation(&sent, bob.id, &by(&bob, NOW + 2))
                .await
                .unwrap()
        );
        let accepted = db.invitation(sent.id).await.unwrap().unwrap();
        assert_eq!(accepted.accepted_at, Some(NOW + 1), "{which}");
        assert!(!accepted.is_pending(NOW + 2));
        assert!(db.invitations(acme.id).await.unwrap().is_empty());
        assert!(
            !db.revoke_invitation(sent.id, &by(&ada, NOW + 2))
                .await
                .unwrap()
        );
        // A member invited again cannot join twice.
        let again = invite(db, acme.id, "bob@example.com", WorkspaceRole::Viewer, &ada).await;
        assert_eq!(
            db.accept_invitation(&again, bob.id, &by(&bob, NOW + 3))
                .await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert!(
            db.invitation(again.id)
                .await
                .unwrap()
                .unwrap()
                .accepted_at
                .is_none()
        );

        // Revoked invitations disappear and stop working.
        assert!(
            db.revoke_invitation(again.id, &by(&ada, NOW + 4))
                .await
                .unwrap()
        );
        assert!(
            !db.revoke_invitation(again.id, &by(&ada, NOW + 5))
                .await
                .unwrap()
        );
        assert_eq!(db.invitation(again.id).await.unwrap(), None, "{which}");
        assert!(!db.invited(acme.id, "bob@example.com", NOW).await.unwrap());
        // So do those of a deleted organization.
        let cy = user(db, "cy@example.com").await;
        let pending = invite(db, acme.id, "cy@example.com", WorkspaceRole::Member, &ada).await;
        assert!(
            db.delete_organization(acme.id, &by(&ada, NOW + 6))
                .await
                .unwrap()
        );
        assert_eq!(db.invitation(pending.id).await.unwrap(), None);
        assert!(
            !db.accept_invitation(&pending, cy.id, &by(&cy, NOW + 7))
                .await
                .unwrap(),
            "{which}"
        );
        assert!(
            db.restore_organization(acme.id, &by(&ada, NOW + 8))
                .await
                .unwrap()
        );
        assert!(
            db.accept_invitation(&pending, cy.id, &by(&cy, NOW + 9))
                .await
                .unwrap()
        );

        let history: Vec<(String, String, Option<i64>)> = sqlx::query_as(
            "SELECT change_type, role, changed_by FROM invitations_history \
             WHERE invitation_id = $1 ORDER BY version",
        )
        .bind(again.id)
        .fetch_all(&db.pool)
        .await
        .unwrap();
        assert_eq!(
            history,
            [
                ("created".to_string(), "viewer".to_string(), Some(ada.id)),
                ("revoked".to_string(), "viewer".to_string(), Some(ada.id)),
            ],
            "{which}"
        );
        let accepted: Vec<(i64, String, Option<i64>)> = sqlx::query_as(
            "SELECT version, change_type, changed_by FROM invitations_history \
             WHERE invitation_id = $1 ORDER BY version",
        )
        .bind(sent.id)
        .fetch_all(&db.pool)
        .await
        .unwrap();
        assert_eq!(
            accepted,
            [
                (1, "created".to_string(), Some(ada.id)),
                (2, "accepted".to_string(), Some(bob.id)),
            ],
            "{which}"
        );
    }
}

#[tokio::test]
async fn users_join_as_they_sign_up() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let acme = db
            .create_organization(&org("Acme", "acme"), ada.id, &by(&ada, NOW))
            .await
            .unwrap();
        // An organization of their own.
        let bob = db
            .create_user_joining(
                &new_user("bob@example.com"),
                Some(&org("Bob Co", "bob-co")),
                None,
            )
            .await
            .unwrap();
        let theirs = db.workspaces(bob.id).await.unwrap();
        assert_eq!(theirs.len(), 2, "{which}");
        assert_eq!(
            (theirs[1].slug.as_deref(), theirs[1].role),
            (Some("bob-co"), WorkspaceRole::Owner)
        );
        let created = &db.workspace_history(theirs[1].id).await.unwrap()[0];
        assert_eq!(created.changed_by, Some(bob.id), "{which}");
        // A slug taken: no account either.
        let taken = db
            .create_user_joining(
                &new_user("cy@example.com"),
                Some(&org("Acme", "acme")),
                None,
            )
            .await;
        assert_eq!(taken, Err(DbError::Conflict), "{which}");
        assert!(
            db.credentials_by_email("cy@example.com")
                .await
                .unwrap()
                .is_none()
        );
        // Through an invitation.
        let invitation = invite(db, acme.id, "cy@example.com", WorkspaceRole::Member, &ada).await;
        let wrong = db
            .create_user_joining(&new_user("dee@example.com"), None, Some(&invitation))
            .await;
        assert!(
            matches!(wrong, Err(DbError::Failed(_))),
            "{which}: {wrong:?}"
        );
        assert!(
            db.credentials_by_email("dee@example.com")
                .await
                .unwrap()
                .is_none()
        );
        let cy = db
            .create_user_joining(&new_user("cy@example.com"), None, Some(&invitation))
            .await
            .unwrap();
        assert_eq!(
            db.workspace_role(acme.id, cy.id).await.unwrap(),
            Some(WorkspaceRole::Member)
        );
    }
}

#[tokio::test]
async fn every_method_reports_failure() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    let ada = user(db, "ada@example.com").await;
    let acme = db
        .create_organization(&org("Acme", "acme"), ada.id, &by(&ada, NOW))
        .await
        .unwrap();
    let invitation = invite(db, acme.id, "bob@example.com", WorkspaceRole::Member, &ada).await;
    db.close().await;
    let failed = |result: Result<(), DbError>| {
        assert!(matches!(result, Err(DbError::Failed(_))), "{result:?}");
    };
    let change = by(&ada, NOW);
    let patch = OrganizationPatch::default();
    failed(
        db.create_organization(&org("B", "bbb"), ada.id, &change)
            .await
            .map(drop),
    );
    failed(db.workspace(acme.id, ada.id).await.map(drop));
    failed(db.organization_slug_taken("acme").await.map(drop));
    failed(
        db.update_organization(acme.id, &patch, &change)
            .await
            .map(drop),
    );
    failed(db.delete_organization(acme.id, &change).await.map(drop));
    failed(db.deleted_organizations(ada.id).await.map(drop));
    failed(db.restore_organization(acme.id, &change).await.map(drop));
    failed(db.workspace_history(acme.id).await.map(drop));
    failed(db.members(acme.id).await.map(drop));
    failed(db.member(acme.id, ada.id).await.map(drop));
    failed(
        db.set_member_role(acme.id, ada.id, WorkspaceRole::Owner, &change)
            .await
            .map(drop),
    );
    failed(db.remove_member(acme.id, ada.id, &change).await.map(drop));
    failed(db.member_history(acme.id).await.map(drop));
    failed(db.ownerless_organizations().await.map(drop));
    failed(db.appoint_owner(acme.id, ada.id, &change).await.map(drop));
    let new = NewInvitation {
        workspace_id: acme.id,
        email: "c@example.com",
        role: WorkspaceRole::Viewer,
        token_hash: "h",
        expires_at: NOW,
        change,
    };
    failed(db.create_invitation(&new).await.map(drop));
    failed(db.invited(acme.id, "c@example.com", NOW).await.map(drop));
    failed(db.invitations(acme.id).await.map(drop));
    failed(db.invitation(invitation.id).await.map(drop));
    failed(db.invitation_by_token("h").await.map(drop));
    failed(db.revoke_invitation(invitation.id, &change).await.map(drop));
    failed(
        db.accept_invitation(&invitation, ada.id, &change)
            .await
            .map(drop),
    );
}

/// The two Owners demote themselves, or leave, at the same moment on
/// PostgreSQL: one succeeds, the other is refused, and the organization
/// keeps an Owner. A third transaction holds the history table, so both
/// writes are under way at once before either can commit. SQLite writes
/// one at a time.
#[tokio::test]
async fn concurrent_owner_changes_keep_an_owner() {
    for leave in [false, true] {
        let Some(t) = testkit::postgres().await else {
            return;
        };
        owner_race(&t.db, leave).await;
    }
}

async fn owner_race(db: &Db, leave: bool) {
    let ada = user(db, "ada@example.com").await;
    let bob = user(db, "bob@example.com").await;
    let acme = db
        .create_organization(&org("Acme", "acme"), ada.id, &by(&ada, NOW))
        .await
        .unwrap();
    join(db, acme.id, &bob, WorkspaceRole::Owner, &ada).await;
    let mut gate = db.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE workspace_members_history IN EXCLUSIVE MODE")
        .execute(&mut *gate)
        .await
        .unwrap();
    let step_down = |who: &User| {
        let (db, workspace_id, user_id, change) = (db.clone(), acme.id, who.id, by(who, NOW + 2));
        tokio::spawn(async move {
            if leave {
                db.remove_member(workspace_id, user_id, &change).await
            } else {
                db.set_member_role(workspace_id, user_id, WorkspaceRole::Admin, &change)
                    .await
            }
            .unwrap()
        })
    };
    let (first, second) = (step_down(&ada), step_down(&bob));
    let both_waiting = async {
        while sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&db.pool)
        .await
        .unwrap()
            < 2
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), both_waiting)
        .await
        .unwrap();
    gate.commit().await.unwrap();
    let done = [first.await.unwrap(), second.await.unwrap()];
    let owners = db
        .members(acme.id)
        .await
        .unwrap()
        .iter()
        .filter(|m| m.role == WorkspaceRole::Owner)
        .count();
    assert_eq!(
        (owners, done.iter().filter(|d| **d).count()),
        (1, 1),
        "leave: {leave}"
    );
}

/// A trigger that makes `event` fail.
fn fault(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
}

/// Each step of each write can fail; the write then fails as a whole.
#[tokio::test]
async fn organization_writes_fail_as_a_whole() {
    // The step, its trigger, and which writes it fails (numbered below).
    let steps: [(&str, &'static str, &[usize]); 17] = [
        (
            "lock",
            fault(
                "BEFORE UPDATE OF updated_at ON workspaces \
                 WHEN OLD.slug = 'acme' AND NEW.name = OLD.name",
            ),
            &[4, 5],
        ),
        (
            "insert",
            fault("BEFORE INSERT ON workspaces WHEN NEW.kind = 'organization'"),
            &[0, 9],
        ),
        (
            "read back",
            "CREATE TRIGGER f AFTER INSERT ON workspaces WHEN NEW.kind = 'organization' BEGIN \
             UPDATE workspaces SET deleted_at = 1 WHERE id = NEW.id; END",
            &[0, 9],
        ),
        (
            "personal read back",
            "CREATE TRIGGER f AFTER INSERT ON workspaces WHEN NEW.kind = 'personal' BEGIN \
             UPDATE workspaces SET personal_user_id = NULL WHERE id = NEW.id; END",
            &[9, 10],
        ),
        (
            "version",
            fault("BEFORE INSERT ON workspaces_history"),
            &[0, 1, 2, 3, 9, 10],
        ),
        (
            "member",
            fault("BEFORE INSERT ON workspace_members"),
            &[0, 8, 9, 10],
        ),
        (
            "member version",
            fault("BEFORE INSERT ON workspace_members_history"),
            &[0, 4, 5, 8, 9, 10],
        ),
        ("update", fault("BEFORE UPDATE OF name ON workspaces"), &[1]),
        (
            "delete",
            fault("BEFORE UPDATE OF deleted_at ON workspaces WHEN NEW.deleted_at IS NOT NULL"),
            &[2],
        ),
        (
            "restore",
            fault("BEFORE UPDATE OF deleted_at ON workspaces WHEN NEW.deleted_at IS NULL"),
            &[3],
        ),
        (
            "role",
            fault("BEFORE UPDATE OF role ON workspace_members"),
            &[4],
        ),
        (
            "remove",
            fault("BEFORE UPDATE OF deleted_at ON workspace_members"),
            &[5],
        ),
        ("invite", fault("BEFORE INSERT ON invitations"), &[6]),
        (
            "invitation read back",
            "CREATE TRIGGER f AFTER INSERT ON invitations BEGIN \
             UPDATE invitations SET created_at = 'poison' WHERE id = NEW.id; END",
            &[6],
        ),
        (
            "invitation version",
            fault("BEFORE INSERT ON invitations_history"),
            &[6, 7, 8, 10],
        ),
        (
            "revoke",
            fault("BEFORE UPDATE OF deleted_at ON invitations"),
            &[7],
        ),
        (
            "accept",
            fault("BEFORE UPDATE OF accepted_at ON invitations"),
            &[8, 10],
        ),
    ];
    for (step, trigger, failing) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let erin = user(db, "erin@example.com").await;
        let change = by(&ada, NOW);
        let acme = db
            .create_organization(&org("Acme", "acme"), ada.id, &change)
            .await
            .unwrap();
        let doomed = db
            .create_organization(&org("Doomed", "doomed"), ada.id, &change)
            .await
            .unwrap();
        let gone = db
            .create_organization(&org("Gone", "gone"), ada.id, &change)
            .await
            .unwrap();
        assert!(db.delete_organization(gone.id, &change).await.unwrap());
        join(db, acme.id, &bob, WorkspaceRole::Member, &ada).await;
        let carol = invite(
            db,
            acme.id,
            "carol@example.com",
            WorkspaceRole::Viewer,
            &ada,
        )
        .await;
        let for_erin = invite(db, acme.id, "erin@example.com", WorkspaceRole::Viewer, &ada).await;
        let for_gina = invite(db, acme.id, "gina@example.com", WorkspaceRole::Viewer, &ada).await;
        db.execute_raw_for_tests(trigger).await;
        let patch = OrganizationPatch {
            name: Some("Renamed"),
            slug: None,
        };
        let new = NewInvitation {
            workspace_id: acme.id,
            email: "dave@example.com",
            role: WorkspaceRole::Viewer,
            token_hash: "dave",
            expires_at: NOW + WEEK,
            change,
        };
        let results = [
            db.create_organization(&org("New", "new"), ada.id, &change)
                .await
                .map(drop),
            db.update_organization(acme.id, &patch, &change)
                .await
                .map(drop),
            db.delete_organization(doomed.id, &change).await.map(drop),
            db.restore_organization(gone.id, &change).await.map(drop),
            db.set_member_role(acme.id, bob.id, WorkspaceRole::Admin, &change)
                .await
                .map(drop),
            db.remove_member(acme.id, bob.id, &change).await.map(drop),
            db.create_invitation(&new).await.map(drop),
            db.revoke_invitation(carol.id, &change).await.map(drop),
            db.accept_invitation(&for_erin, erin.id, &by(&erin, NOW))
                .await
                .map(drop),
            db.create_user_joining(
                &new_user("frank@example.com"),
                Some(&org("F", "frank")),
                None,
            )
            .await
            .map(drop),
            db.create_user_joining(&new_user("gina@example.com"), None, Some(&for_gina))
                .await
                .map(drop),
        ];
        let failed: Vec<usize> = (0..results.len())
            .filter(|n| results[*n].is_err())
            .collect();
        assert_eq!(failed, failing, "{step}: {results:?}");
        if failing.contains(&9) {
            assert!(
                db.credentials_by_email("frank@example.com")
                    .await
                    .unwrap()
                    .is_none(),
                "{step}"
            );
        }
        if failing.contains(&8) {
            assert_eq!(
                db.workspace_role(acme.id, erin.id).await.unwrap(),
                None,
                "{step}"
            );
        }
    }
}

mod succession;
