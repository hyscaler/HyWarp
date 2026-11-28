// SPDX-License-Identifier: AGPL-3.0-or-later

//! Deleting an organization's last Owner, and a site admin's repair
//! (docs/adr/0012-organization-details.md).

use super::*;

/// `user` joins through a new invitation in `role` at `at`.
async fn join_at(
    db: &Db,
    workspace_id: i64,
    user: &User,
    role: WorkspaceRole,
    inviter: &User,
    at: i64,
) {
    let invitation = invite(db, workspace_id, &user.email, role, inviter).await;
    assert!(
        db.accept_invitation(&invitation, user.id, &by(user, at))
            .await
            .unwrap()
    );
}

/// A new organization of `owner`'s, named and slugged `name`.
async fn organization(db: &Db, name: &str, owner: &User) -> i64 {
    db.create_organization(&org(name, name), owner.id, &by(owner, NOW))
        .await
        .unwrap()
        .id
}

async fn role_of(db: &Db, workspace_id: i64, user: &User) -> Option<WorkspaceRole> {
    db.workspace_role(workspace_id, user.id).await.unwrap()
}

fn succession(promoted: &[(i64, i64)], deleted: &[i64], ownerless: &[i64]) -> Option<Succession> {
    Some(Succession {
        promoted: promoted.to_vec(),
        deleted: deleted.to_vec(),
        ownerless: ownerless.to_vec(),
    })
}

/// Deleting the only Owner's account hands each organization on in the
/// same write: to the longest-standing Admin, else Member; never to a
/// Viewer; an organization with nobody left is deleted with them.
#[tokio::test]
async fn deleting_the_last_owner_hands_on() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let root = user(db, "root@example.com").await;
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let cy = user(db, "cy@example.com").await;
        let dan = user(db, "dan@example.com").await;
        let eve = user(db, "eve@example.com").await;
        let zed = user(db, "zed@example.com").await;
        let admins = organization(db, "admins", &ada).await;
        let members = organization(db, "members", &ada).await;
        let viewers = organization(db, "viewers", &ada).await;
        let alone = organization(db, "alone", &ada).await;
        let shared = organization(db, "shared", &ada).await;
        let gone = organization(db, "gone", &ada).await;
        let other = organization(db, "other", &bob).await;
        // The earliest live Admin wins over an earlier Member, an Admin
        // whose account is deleted, and an Admin with a lower ID who
        // joined later; two who joined at once go by ID.
        join_at(db, admins, &bob, WorkspaceRole::Member, &ada, NOW + 1).await;
        join_at(db, admins, &zed, WorkspaceRole::Admin, &ada, NOW + 1).await;
        join_at(db, admins, &cy, WorkspaceRole::Admin, &ada, NOW + 5).await;
        join_at(db, admins, &dan, WorkspaceRole::Admin, &ada, NOW + 3).await;
        join_at(db, admins, &eve, WorkspaceRole::Admin, &ada, NOW + 3).await;
        // The earliest Member, never the earlier Viewer.
        join_at(db, members, &eve, WorkspaceRole::Viewer, &ada, NOW + 1).await;
        join_at(db, members, &cy, WorkspaceRole::Member, &ada, NOW + 2).await;
        join_at(db, members, &bob, WorkspaceRole::Member, &ada, NOW + 2).await;
        // A Viewer, and a Member whose account is deleted.
        join_at(db, viewers, &eve, WorkspaceRole::Viewer, &ada, NOW + 1).await;
        join_at(db, viewers, &zed, WorkspaceRole::Member, &ada, NOW + 1).await;
        // Another Owner: nothing changes.
        join_at(db, shared, &bob, WorkspaceRole::Owner, &ada, NOW + 1).await;
        join_at(db, shared, &cy, WorkspaceRole::Admin, &ada, NOW + 1).await;
        // A deleted organization stays as it is.
        join_at(db, gone, &bob, WorkspaceRole::Member, &ada, NOW + 1).await;
        assert!(
            db.delete_organization(gone, &by(&ada, NOW + 2))
                .await
                .unwrap()
        );
        // An organization ada is no Owner of.
        join_at(db, other, &ada, WorkspaceRole::Admin, &bob, NOW + 1).await;
        assert_eq!(db.ownerless_organizations().await.unwrap(), [], "{which}");
        assert_eq!(
            db.delete_user(zed.id, &by(&root, NOW + 9)).await.unwrap(),
            succession(&[], &[], &[]),
            "{which}"
        );
        let before = db.member_history(admins).await.unwrap().len();

        assert_eq!(
            db.delete_user(ada.id, &by(&root, NOW + 10)).await.unwrap(),
            succession(&[(admins, dan.id), (members, cy.id)], &[alone], &[viewers]),
            "{which}"
        );
        let owner = Some(WorkspaceRole::Owner);
        assert_eq!(role_of(db, admins, &dan).await, owner, "{which}");
        assert_eq!(role_of(db, admins, &eve).await, Some(WorkspaceRole::Admin));
        assert_eq!(role_of(db, admins, &cy).await, Some(WorkspaceRole::Admin));
        assert_eq!(role_of(db, admins, &bob).await, Some(WorkspaceRole::Member));
        assert_eq!(role_of(db, members, &cy).await, owner, "{which}");
        assert_eq!(
            role_of(db, members, &bob).await,
            Some(WorkspaceRole::Member)
        );
        assert_eq!(
            role_of(db, members, &eve).await,
            Some(WorkspaceRole::Viewer)
        );
        assert_eq!(
            role_of(db, viewers, &eve).await,
            Some(WorkspaceRole::Viewer)
        );
        assert_eq!(role_of(db, shared, &bob).await, owner, "{which}");
        assert_eq!(role_of(db, shared, &cy).await, Some(WorkspaceRole::Admin));
        assert_eq!(role_of(db, other, &ada).await, Some(WorkspaceRole::Admin));
        let gone_members: Vec<(i64, WorkspaceRole)> = db
            .members(gone)
            .await
            .unwrap()
            .iter()
            .map(|m| (m.user_id, m.role))
            .collect();
        assert_eq!(
            gone_members,
            [(bob.id, WorkspaceRole::Member)],
            "{which}: ada's account is deleted"
        );
        assert_eq!(db.workspace(alone, ada.id).await.unwrap(), None, "{which}");
        let history = db.member_history(admins).await.unwrap();
        assert_eq!(history.len(), before + 1, "{which}");
        let last = history.last().unwrap();
        assert_eq!(
            (
                last.user_id,
                last.change_type.as_str(),
                last.role.as_str(),
                last.changed_at,
                last.changed_by
            ),
            (dan.id, "updated", "owner", NOW + 10, Some(root.id)),
            "{which}"
        );
        let promoted = db.member(admins, dan.id).await.unwrap().unwrap();
        assert_eq!(
            (promoted.updated_at, promoted.updated_by),
            (NOW + 10, Some(root.id)),
            "{which}"
        );
        let last = db.workspace_history(alone).await.unwrap().pop().unwrap();
        assert_eq!(
            (last.change_type.as_str(), last.changed_by),
            ("deleted", Some(root.id)),
            "{which}"
        );
        assert_eq!(
            db.ownerless_organizations().await.unwrap(),
            [Organization {
                id: viewers,
                name: "viewers".into(),
                slug: Some("viewers".into()),
                created_at: NOW,
            }],
            "{which}"
        );

        // A site admin repairs the organization left with a Viewer.
        let repair = by(&root, NOW + 11);
        let personal = db.workspaces(bob.id).await.unwrap()[0].id;
        for (workspace, member, expected) in [
            (viewers, bob.id, Appointment::NotFound),
            (viewers, zed.id, Appointment::NotFound),
            (viewers, ada.id, Appointment::NotFound),
            (-1, eve.id, Appointment::NotFound),
            (gone, bob.id, Appointment::NotFound),
            (personal, bob.id, Appointment::NotFound),
            (shared, eve.id, Appointment::NotFound),
            (shared, cy.id, Appointment::HasOwner),
            (viewers, eve.id, Appointment::Done),
            (viewers, eve.id, Appointment::HasOwner),
        ] {
            assert_eq!(
                db.appoint_owner(workspace, member, &repair).await.unwrap(),
                expected,
                "{which}: {workspace} {member}"
            );
        }
        assert_eq!(role_of(db, viewers, &eve).await, owner, "{which}");
        assert_eq!(role_of(db, shared, &cy).await, Some(WorkspaceRole::Admin));
        let last = db.member_history(viewers).await.unwrap().pop().unwrap();
        assert_eq!(
            (last.user_id, last.role.as_str(), last.changed_by),
            (eve.id, "owner", Some(root.id)),
            "{which}"
        );
        assert_eq!(db.ownerless_organizations().await.unwrap(), [], "{which}");

        // Restoring the user undoes no promotion, and the organization
        // deleted with them is theirs to restore.
        assert!(db.restore_user(ada.id, &repair).await.unwrap().is_some());
        assert_eq!(role_of(db, admins, &dan).await, owner, "{which}");
        assert_eq!(role_of(db, admins, &ada).await, owner, "{which}");
        let restorable: Vec<i64> = db
            .deleted_organizations(ada.id)
            .await
            .unwrap()
            .iter()
            .map(|d| d.workspace.id)
            .collect();
        assert_eq!(restorable, [alone, gone], "{which}");
        assert!(
            db.restore_organization(alone, &by(&ada, NOW + 12))
                .await
                .unwrap()
        );
        assert_eq!(role_of(db, alone, &ada).await, owner, "{which}");

        // ada is an Owner again beside those made Owner in her place, so
        // deleting them hands nothing on.
        for heir in [&eve, &cy] {
            assert_eq!(
                db.delete_user(heir.id, &repair).await.unwrap(),
                succession(&[], &[], &[]),
                "{which}: {}",
                heir.email
            );
        }
        assert_eq!(role_of(db, viewers, &ada).await, owner, "{which}");
        assert_eq!(db.delete_user(cy.id, &repair).await.unwrap(), None);
    }
}

/// Each step of handing on, and of a site admin's repair, can fail; the
/// write then fails as a whole.
#[tokio::test]
async fn handing_on_fails_as_a_whole() {
    // The step, its trigger, and which of the four writes below it fails.
    let steps: [(&str, &'static str, [bool; 4]); 7] = [
        (
            "owned",
            "DROP TABLE workspace_members",
            [true, true, true, true],
        ),
        (
            "lock",
            fault("BEFORE UPDATE OF updated_at ON workspaces"),
            [true, true, true, true],
        ),
        (
            "count",
            "CREATE TRIGGER f AFTER UPDATE OF updated_at ON workspaces BEGIN \
             UPDATE workspaces SET deleted_at = 1 WHERE id = NEW.id; END",
            [true, true, true, false],
        ),
        (
            "promote",
            fault("BEFORE UPDATE OF role ON workspace_members"),
            [true, false, false, true],
        ),
        (
            "promotion version",
            fault("BEFORE INSERT ON workspace_members_history"),
            [true, false, false, true],
        ),
        (
            "delete version",
            fault("BEFORE INSERT ON workspaces_history"),
            [false, false, true, false],
        ),
        (
            "delete",
            fault("BEFORE UPDATE OF deleted_at ON workspaces WHEN NEW.deleted_at IS NOT NULL"),
            [false, false, true, false],
        ),
    ];
    for (step, trigger, failing) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let cy = user(db, "cy@example.com").await;
        let dan = user(db, "dan@example.com").await;
        let eve = user(db, "eve@example.com").await;
        // ada's organization goes to bob, cy's is left to a Viewer, dan's
        // is deleted with him, and eve's waits for a site admin.
        let promoted = organization(db, "promoted", &ada).await;
        join(db, promoted, &bob, WorkspaceRole::Member, &ada).await;
        let ownerless = organization(db, "ownerless", &cy).await;
        join(db, ownerless, &dan, WorkspaceRole::Viewer, &cy).await;
        organization(db, "alone", &dan).await;
        let repaired = organization(db, "repaired", &eve).await;
        join(db, repaired, &bob, WorkspaceRole::Viewer, &eve).await;
        let change = by(&ada, NOW + 2);
        assert_eq!(
            db.delete_user(eve.id, &change).await.unwrap(),
            succession(&[], &[], &[repaired])
        );
        db.execute_raw_for_tests(trigger).await;
        let results = [
            db.delete_user(ada.id, &change).await.map(drop),
            db.delete_user(cy.id, &change).await.map(drop),
            db.delete_user(dan.id, &change).await.map(drop),
            db.appoint_owner(repaired, bob.id, &change).await.map(drop),
        ];
        let failed: Vec<bool> = results.iter().map(Result::is_err).collect();
        assert_eq!(failed, failing, "{step}: {results:?}");
        for (user, failed) in [(&ada, failing[0]), (&cy, failing[1]), (&dan, failing[2])] {
            assert_eq!(
                db.user(user.id).await.unwrap().is_some(),
                failed,
                "{step}: {}",
                user.email
            );
        }
    }
}

/// The two Owners' accounts are deleted at the same moment on PostgreSQL:
/// each write has marked its user deleted before either counts the
/// Owners left, so without the lock each would still count the other and
/// nobody would be made Owner. A third transaction holds the sessions
/// table, which both writes clear next. SQLite writes one at a time.
#[tokio::test]
async fn concurrent_owner_deletions_hand_on() {
    let Some(t) = testkit::postgres().await else {
        return;
    };
    let db = &t.db;
    let ada = user(db, "ada@example.com").await;
    let bob = user(db, "bob@example.com").await;
    let cy = user(db, "cy@example.com").await;
    let acme = organization(db, "acme", &ada).await;
    join(db, acme, &bob, WorkspaceRole::Owner, &ada).await;
    join(db, acme, &cy, WorkspaceRole::Member, &ada).await;
    let mut gate = db.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE sessions IN EXCLUSIVE MODE")
        .execute(&mut *gate)
        .await
        .unwrap();
    let delete = |who: &User| {
        let (db, id, change) = (db.clone(), who.id, by(who, NOW + 2));
        tokio::spawn(async move { db.delete_user(id, &change).await.unwrap() })
    };
    let (first, second) = (delete(&ada), delete(&bob));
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
    let promoted: Vec<(i64, i64)> = [first.await.unwrap(), second.await.unwrap()]
        .into_iter()
        .flatten()
        .flat_map(|succession| succession.promoted)
        .collect();
    assert_eq!(promoted, [(acme, cy.id)]);
    assert_eq!(role_of(db, acme, &cy).await, Some(WorkspaceRole::Owner));
}
