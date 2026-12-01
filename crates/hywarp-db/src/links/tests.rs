// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit::{self, TestDb};
use crate::{NewUser, Role, User};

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
        role: Role::Member,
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

async fn personal(db: &Db, user: &User) -> Workspace {
    let mut workspaces = db.workspaces(user.id).await.unwrap();
    assert_eq!(workspaces.len(), 1);
    workspaces.remove(0)
}

fn new_link<'a>(
    workspace: &Workspace,
    slug: &'a str,
    target: &'a str,
    change: Change,
) -> NewLink<'a> {
    NewLink {
        workspace_id: workspace.id,
        slug,
        target_url: target,
        title: "",
        expires_at: None,
        disabled_at: None,
        mobile_only: false,
        tags: &[],
        change,
    }
}

/// An organization with `user` in `role`, inserted directly so the test
/// needs no owner flow.
async fn organization(db: &Db, user: &User, role: &'static str) -> i64 {
    let insert: &'static str = format!(
        "INSERT INTO workspaces (kind, name, slug, created_at, updated_at) \
         VALUES ('organization', 'Acme {role}', 'acme-{role}', {NOW}, {NOW})"
    )
    .leak();
    db.execute_raw_for_tests(insert).await;
    let member: &'static str = format!(
        "INSERT INTO workspace_members (workspace_id, user_id, role, created_at, updated_at) \
         SELECT id, {}, '{role}', {NOW}, {NOW} FROM workspaces WHERE slug = 'acme-{role}'",
        user.id
    )
    .leak();
    db.execute_raw_for_tests(member).await;
    db.workspaces(user.id)
        .await
        .unwrap()
        .into_iter()
        .find(|w| w.slug.as_deref() == Some(&format!("acme-{role}")))
        .unwrap()
        .id
}

#[test]
fn roles() {
    use WorkspaceRole::*;
    for role in [Owner, Admin, Member, Viewer] {
        assert_eq!(WorkspaceRole::parse(role.as_str()), Some(role));
    }
    assert_eq!(WorkspaceRole::parse("root"), None);
    assert_eq!(WorkspaceKind::Personal.as_str(), "personal");
    assert_eq!(WorkspaceKind::Organization.as_str(), "organization");
    let (me, other) = (1, 2);
    // Who may create, change any link, and change a link `me` made or
    // `other` made.
    let table = [
        (Owner, true, true, true, true),
        (Admin, true, true, true, true),
        (Member, true, false, true, false),
        (Viewer, false, false, false, false),
    ];
    for (role, create, any, mine, theirs) in table {
        assert_eq!(role.can_create(), create, "{role:?}");
        assert_eq!(role.can_change_any(), any, "{role:?}");
        assert_eq!(role.can_change(Some(me), me), mine, "{role:?}");
        assert_eq!(role.can_change(Some(other), me), theirs, "{role:?}");
        // A link with no recorded creator is changed by admins only.
        assert_eq!(role.can_change(None, me), any, "{role:?}");
    }
}

#[test]
fn search_patterns() {
    assert_eq!(like_pattern(None), "%%");
    assert_eq!(like_pattern(Some("  ")), "%%");
    assert_eq!(like_pattern(Some(" Ab ")), "%ab%");
    assert_eq!(like_pattern(Some("5%_!")), "%5!%!_!!%");
}

#[tokio::test]
async fn workspaces() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let mine = personal(db, &ada).await;
        assert_eq!(
            mine,
            Workspace {
                id: mine.id,
                kind: WorkspaceKind::Personal,
                name: "Personal".into(),
                slug: None,
                role: WorkspaceRole::Owner,
                created_at: NOW,
                description: String::new(),
                logo_hash: None,
                link_defaults: None,
            },
            "{which}"
        );
        assert_ne!(personal(db, &bob).await.id, mine.id, "{which}");
        assert_eq!(
            db.workspace_role(mine.id, ada.id).await.unwrap(),
            Some(WorkspaceRole::Owner)
        );
        assert_eq!(db.workspace_role(mine.id, bob.id).await.unwrap(), None);
        assert_eq!(db.workspace_role(-1, ada.id).await.unwrap(), None);

        // Organizations follow the personal workspace, by name.
        let viewer = organization(db, &ada, "viewer").await;
        let admin = organization(db, &ada, "admin").await;
        let all = db.workspaces(ada.id).await.unwrap();
        let order: Vec<(i64, WorkspaceKind, WorkspaceRole)> =
            all.iter().map(|w| (w.id, w.kind, w.role)).collect();
        assert_eq!(
            order,
            [
                (mine.id, WorkspaceKind::Personal, WorkspaceRole::Owner),
                (admin, WorkspaceKind::Organization, WorkspaceRole::Admin),
                (viewer, WorkspaceKind::Organization, WorkspaceRole::Viewer),
            ],
            "{which}"
        );
        assert_eq!(
            db.workspace_role(viewer, ada.id).await.unwrap(),
            Some(WorkspaceRole::Viewer)
        );
        // A deleted workspace is gone for its members.
        db.execute_raw_for_tests(
            "UPDATE workspaces SET deleted_at = 1, deleted_id = id WHERE slug = 'acme-viewer'",
        )
        .await;
        assert_eq!(db.workspace_role(viewer, ada.id).await.unwrap(), None);
        assert_eq!(db.workspaces(ada.id).await.unwrap().len(), 2, "{which}");
    }
}

#[tokio::test]
async fn links() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let (mine, theirs) = (personal(db, &ada).await, personal(db, &bob).await);

        let launch = db
            .create_link(&NewLink {
                title: "Launch post",
                ..new_link(&mine, "Launch", "https://example.com/launch", by(&ada, NOW))
            })
            .await
            .unwrap();
        assert_eq!(
            launch,
            Link {
                id: launch.id,
                workspace_id: mine.id,
                slug: "Launch".into(),
                target_url: "https://example.com/launch".into(),
                title: "Launch post".into(),
                created_at: NOW,
                updated_at: NOW,
                created_by: Some(ada.id),
                updated_by: Some(ada.id),
                deleted_at: None,
                deleted_by: None,
                expires_at: None,
                disabled_at: None,
                mobile_only: Flag(false),
                clicks: 0,
                taken_down_at: None,
                takedown_reason: None,
            },
            "{which}"
        );
        // Slugs are one address space, case-sensitive.
        assert_eq!(
            db.create_link(&new_link(
                &theirs,
                "Launch",
                "https://b.example",
                by(&bob, NOW)
            ))
            .await,
            Err(DbError::Conflict),
            "{which}"
        );
        let lower = db
            .create_link(&new_link(
                &theirs,
                "launch",
                "https://b.example/100%_off",
                by(&bob, NOW),
            ))
            .await
            .unwrap();
        assert_eq!(db.link(launch.id).await.unwrap(), Some(launch.clone()));
        assert_eq!(db.link(-1).await.unwrap(), None);
        assert_eq!(
            db.link_target("Launch").await.unwrap(),
            Some(LinkTarget {
                id: launch.id,
                target_url: "https://example.com/launch".into(),
                expires_at: None,
                disabled_at: None,
                mobile_only: Flag(false),
                taken_down_at: None,
                title: "Launch post".into(),
                organization_name: None,
            }),
            "{which}"
        );
        assert_eq!(db.link_target("LAUNCH").await.unwrap(), None, "{which}");

        // Lists: newest first, searched without regard to case, paged.
        for n in 0..3 {
            let slug: &'static str = format!("s{n}").leak();
            db.create_link(&new_link(
                &mine,
                slug,
                "https://example.com/x",
                by(&ada, NOW + n),
            ))
            .await
            .unwrap();
        }
        let (page, total) = db.list_links(mine.id, None, None, 2, 0).await.unwrap();
        let slugs: Vec<&str> = page.iter().map(|l| l.slug.as_str()).collect();
        assert_eq!((slugs, total), (vec!["s2", "s1"], 4), "{which}");
        let (page, _) = db.list_links(mine.id, None, None, 2, 2).await.unwrap();
        assert_eq!(
            page.iter().map(|l| l.slug.as_str()).collect::<Vec<_>>(),
            ["s0", "Launch"]
        );
        for search in ["LAUNCH", "example.com/LAUNCH", "launch POST"] {
            let (found, total) = db
                .list_links(mine.id, Some(search), None, 10, 0)
                .await
                .unwrap();
            assert_eq!(
                (found, total),
                (vec![launch.clone()], 1),
                "{which} {search}"
            );
        }
        // The search's own wildcards are taken literally.
        let (found, total) = db
            .list_links(theirs.id, Some("%_"), None, 10, 0)
            .await
            .unwrap();
        assert_eq!((found, total), (vec![lower.clone()], 1), "{which}");
        let (found, total) = db
            .list_links(mine.id, Some("%_"), None, 10, 0)
            .await
            .unwrap();
        assert_eq!((found.len(), total), (0, 0), "{which}");

        let patch = LinkPatch {
            slug: Some("go"),
            target_url: Some("https://example.com/new"),
            title: Some(""),
            ..LinkPatch::default()
        };
        let updated = db
            .update_link(launch.id, &patch, &by(&bob, NOW + 10))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                updated.slug.as_str(),
                updated.target_url.as_str(),
                updated.title.as_str()
            ),
            ("go", "https://example.com/new", ""),
        );
        assert_eq!(
            (updated.updated_at, updated.updated_by),
            (NOW + 10, Some(bob.id))
        );
        assert_eq!(
            (updated.created_at, updated.created_by),
            (NOW, Some(ada.id))
        );
        assert_eq!(db.link_target("Launch").await.unwrap(), None);
        let unchanged = db
            .update_link(launch.id, &LinkPatch::default(), &by(&ada, NOW + 11))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(unchanged.slug, "go");
        assert_eq!(
            db.update_link(
                launch.id,
                &LinkPatch {
                    slug: Some("launch"),
                    ..LinkPatch::default()
                },
                &by(&ada, NOW)
            )
            .await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert_eq!(
            db.update_link(-1, &patch, &by(&ada, NOW)).await.unwrap(),
            None
        );

        // Deletes and restores.
        assert!(
            db.delete_link(launch.id, &by(&ada, NOW + 20))
                .await
                .unwrap()
        );
        assert!(
            !db.delete_link(launch.id, &by(&ada, NOW + 21))
                .await
                .unwrap()
        );
        assert_eq!(db.link_target("go").await.unwrap(), None);
        let deleted = db.link(launch.id).await.unwrap().unwrap();
        assert_eq!(
            (deleted.deleted_at, deleted.deleted_by),
            (Some(NOW + 20), Some(ada.id))
        );
        assert_eq!(
            db.update_link(launch.id, &patch, &by(&ada, NOW))
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            db.list_links(mine.id, None, None, 10, 0).await.unwrap().1,
            3
        );
        let (gone, total) = db.list_deleted_links(mine.id, 10, 0).await.unwrap();
        assert_eq!((gone, total), (vec![deleted.clone()], 1), "{which}");
        assert_eq!(db.list_deleted_links(theirs.id, 10, 0).await.unwrap().1, 0);

        let restored = db
            .restore_link(launch.id, &by(&bob, NOW + 30))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (restored.deleted_at, restored.updated_by),
            (None, Some(bob.id))
        );
        assert_eq!(
            db.link_target("go")
                .await
                .unwrap()
                .map(|found| found.target_url),
            Some("https://example.com/new".into())
        );
        assert_eq!(
            db.restore_link(launch.id, &by(&ada, NOW)).await.unwrap(),
            None
        );
        // A restore whose slug was taken in the meantime.
        assert!(
            db.delete_link(launch.id, &by(&ada, NOW + 40))
                .await
                .unwrap()
        );
        db.create_link(&new_link(
            &theirs,
            "go",
            "https://b.example/go",
            by(&bob, NOW + 41),
        ))
        .await
        .unwrap();
        assert_eq!(
            db.restore_link(launch.id, &by(&ada, NOW + 42)).await,
            Err(DbError::Conflict),
            "{which}"
        );

        // Every change kept a version.
        let history = db.link_history(launch.id).await.unwrap();
        let kinds: Vec<(i64, &str, &str)> = history
            .iter()
            .map(|v| (v.version, v.change_type.as_str(), v.slug.as_str()))
            .collect();
        assert_eq!(
            kinds,
            [
                (1, "created", "Launch"),
                (2, "updated", "go"),
                (3, "updated", "go"),
                (4, "deleted", "go"),
                (5, "restored", "go"),
                (6, "deleted", "go"),
            ],
            "{which}"
        );
        assert_eq!(history[1].changed_by, Some(bob.id));
        assert_eq!(history[0].title, "Launch post");
        assert_eq!(history[1].target_url, "https://example.com/new");
        assert_eq!(history[1].changed_at, NOW + 10);
        assert!(db.link_history(-1).await.unwrap().is_empty());

        // A deleted workspace's links no longer redirect.
        db.execute_raw_for_tests("UPDATE workspaces SET deleted_at = 1")
            .await;
        assert_eq!(db.link_target("s0").await.unwrap(), None, "{which}");
    }
}

#[tokio::test]
async fn every_method_reports_failure() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    let ada = user(db, "ada@example.com").await;
    let mine = personal(db, &ada).await;
    db.close().await;
    let failed = |result: Result<(), DbError>| {
        assert!(matches!(result, Err(DbError::Failed(_))), "{result:?}");
    };
    let change = by(&ada, NOW);
    failed(db.workspaces(ada.id).await.map(drop));
    failed(db.workspace_role(mine.id, ada.id).await.map(drop));
    failed(
        db.create_link(&new_link(&mine, "a", "https://e.com", change))
            .await
            .map(drop),
    );
    failed(db.link(1).await.map(drop));
    failed(db.link_target("a").await.map(drop));
    failed(db.list_links(mine.id, None, None, 1, 0).await.map(drop));
    failed(db.list_deleted_links(mine.id, 1, 0).await.map(drop));
    failed(
        db.update_link(1, &LinkPatch::default(), &change)
            .await
            .map(drop),
    );
    failed(db.delete_link(1, &change).await.map(drop));
    failed(db.restore_link(1, &change).await.map(drop));
    failed(db.link_history(1).await.map(drop));
    failed(
        db.import_links(&[new_link(&mine, "a", "https://e.com", change)])
            .await
            .map(drop),
    );
    failed(db.workspace_links(mine.id).await.map(drop));
}

/// An import creates every link, each with its first version, or none.
#[tokio::test]
async fn imports_are_all_or_nothing() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let mine = personal(db, &ada).await;
        let bobs = personal(db, &bob).await;
        let change = by(&ada, NOW);
        db.create_link(&new_link(&bobs, "taken", "https://e.com", by(&bob, NOW)))
            .await
            .unwrap();
        let gone = db
            .create_link(&new_link(&mine, "gone", "https://e.com", change))
            .await
            .unwrap();
        assert!(db.delete_link(gone.id, &change).await.unwrap());

        // A slug live anywhere stops the whole import; a deleted one does
        // not count.
        let batch = [
            new_link(&mine, "a", "https://e.com/a", change),
            new_link(&mine, "taken", "https://e.com/t", change),
            new_link(&mine, "gone", "https://e.com/g", change),
            new_link(&bobs, "taken", "https://e.com/t", change),
        ];
        assert_eq!(
            db.import_links(&batch).await.unwrap(),
            Imported::Taken(vec![1, 3]),
            "{which}"
        );
        assert_eq!(db.link_target("a").await.unwrap(), None, "{which}");

        // The same slug twice is a conflict, and nothing is created.
        let twice = [
            new_link(&mine, "a", "https://e.com/a", change),
            new_link(&mine, "a", "https://e.com/a", change),
        ];
        assert_eq!(
            db.import_links(&twice).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert_eq!(db.link_target("a").await.unwrap(), None, "{which}");

        let batch = [
            NewLink {
                title: "First",
                expires_at: Some(NOW + 60),
                ..new_link(&mine, "a", "https://e.com/a", change)
            },
            NewLink {
                disabled_at: Some(NOW),
                mobile_only: false,
                ..new_link(&mine, "gone", "https://e.com/g", change)
            },
        ];
        let Imported::Created {
            links: created,
            tags,
        } = db.import_links(&batch).await.unwrap()
        else {
            panic!("{which}: not created");
        };
        assert!(tags.is_empty(), "{which}");
        let made: Vec<String> = created
            .iter()
            .map(|link| {
                format!(
                    "{} {:?} {:?} {:?} {:?}",
                    link.slug, link.title, link.expires_at, link.disabled_at, link.created_by
                )
            })
            .collect();
        assert_eq!(
            made,
            [
                format!("a \"First\" Some({}) None Some({})", NOW + 60, ada.id),
                format!("gone \"\" None Some({NOW}) Some({})", ada.id),
            ],
            "{which}"
        );
        for link in &created {
            let history = db.link_history(link.id).await.unwrap();
            assert_eq!(history.len(), 1, "{which}");
            assert_eq!(history[0].change_type, "created", "{which}");
        }
        assert_eq!(
            db.import_links(&[]).await.unwrap(),
            Imported::Created {
                links: Vec::new(),
                tags: Vec::new()
            },
            "{which}"
        );

        // Tags: the ones the workspace lacks are created once, for the
        // first link that names them, and reported in that order.
        let old = db.create_tag(mine.id, "Old", &change).await.unwrap();
        let first = ["New".to_string(), "old".to_string()];
        let second = ["Other".to_string(), "new".to_string()];
        let batch = [
            NewLink {
                tags: &first,
                ..new_link(&mine, "t1", "https://e.com/1", change)
            },
            NewLink {
                tags: &second,
                ..new_link(&mine, "t2", "https://e.com/2", change)
            },
        ];
        let Imported::Created { links, tags } = db.import_links(&batch).await.unwrap() else {
            panic!("{which}: not created");
        };
        let mut made = Vec::new();
        for id in &tags {
            made.push(db.tag(*id).await.unwrap().unwrap().name);
        }
        assert_eq!(made, ["New", "Other"], "{which}");
        assert!(!tags.contains(&old.id), "{which}");
        assert_eq!(
            db.link_tag_names(links[0].id).await.unwrap(),
            ["New", "Old"],
            "{which}"
        );
        assert_eq!(
            db.link_tag_names(links[1].id).await.unwrap(),
            ["New", "Other"],
            "{which}"
        );
        for link in &links {
            assert!(db.delete_link(link.id, &change).await.unwrap(), "{which}");
        }

        // The export: live links of the workspace, oldest first.
        let exported: Vec<i64> = db
            .workspace_links(mine.id)
            .await
            .unwrap()
            .iter()
            .map(|link| link.id)
            .collect();
        assert_eq!(exported, [created[0].id, created[1].id], "{which}");
        assert_eq!(db.workspace_links(bobs.id).await.unwrap().len(), 1);
    }
}

/// An import that fails part way creates nothing.
#[tokio::test]
async fn imports_failing_part_way() {
    for trigger in [
        "DROP TABLE links_history",
        fault("BEFORE INSERT ON links WHEN NEW.slug = 'b'"),
    ] {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;
        let change = by(&ada, NOW);
        db.execute_raw_for_tests(trigger).await;
        let batch = [
            new_link(&mine, "a", "https://e.com", change),
            new_link(&mine, "b", "https://e.com", change),
        ];
        let imported = db.import_links(&batch).await;
        assert!(matches!(imported, Err(DbError::Failed(_))), "{imported:?}");
        assert!(
            db.workspace_links(mine.id).await.unwrap().is_empty(),
            "{trigger}"
        );
    }
    // The slugs cannot even be looked up.
    let t = testkit::sqlite().await;
    let ada = user(&t.db, "ada@example.com").await;
    let mine = personal(&t.db, &ada).await;
    t.db.execute_raw_for_tests("DROP TABLE links").await;
    let imported =
        t.db.import_links(&[new_link(&mine, "a", "https://e.com", by(&ada, NOW))])
            .await;
    assert!(matches!(imported, Err(DbError::Failed(_))), "{imported:?}");
}

/// A trigger that makes `event` fail.
fn fault(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
}

/// A user and their workspace are created together or not at all.
#[tokio::test]
async fn a_user_without_their_workspace_is_not_created() {
    for event in [
        "BEFORE INSERT ON workspaces",
        "BEFORE INSERT ON workspace_members",
    ] {
        let t = testkit::sqlite().await;
        t.db.execute_raw_for_tests(fault(event)).await;
        let created =
            t.db.create_user(&NewUser {
                email: "a@example.com",
                name: "A",
                role: Role::Member,
                password_hash: "h",
                change: Change { at: NOW, by: None },
                email_verified: true,
            })
            .await;
        assert!(matches!(created, Err(DbError::Failed(_))), "{event}");
        assert_eq!(t.db.count_users().await.unwrap(), 0, "{event}");
    }
}

/// Each step of each write can fail; the write then fails as a whole and
/// changes nothing.
#[tokio::test]
async fn link_writes_fail_as_a_whole() {
    let poison = "CREATE TRIGGER f AFTER INSERT ON links BEGIN \
                  UPDATE links SET created_at = 'poison' WHERE id = NEW.id; END";
    // The step, its trigger, and which writes it fails: 0 create, 1 update,
    // 2 delete, 3 restore. Every write keeps a version.
    let steps: [(&str, &'static str, &[usize]); 6] = [
        ("insert", fault("BEFORE INSERT ON links"), &[0]),
        ("read back", poison, &[0]),
        (
            "version",
            fault("BEFORE INSERT ON links_history"),
            &[0, 1, 2, 3],
        ),
        ("update", fault("BEFORE UPDATE OF slug ON links"), &[1]),
        (
            "delete",
            fault("BEFORE UPDATE OF deleted_at ON links WHEN NEW.deleted_at IS NOT NULL"),
            &[2],
        ),
        (
            "restore",
            fault("BEFORE UPDATE OF deleted_at ON links WHEN NEW.deleted_at IS NULL"),
            &[3],
        ),
    ];
    for (step, trigger, failing) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;
        let change = by(&ada, NOW);
        let live = db
            .create_link(&new_link(&mine, "live", "https://e.com", change))
            .await
            .unwrap();
        let gone = db
            .create_link(&new_link(&mine, "gone", "https://e.com", change))
            .await
            .unwrap();
        assert!(db.delete_link(gone.id, &change).await.unwrap());
        db.execute_raw_for_tests(trigger).await;
        let patch = LinkPatch {
            slug: Some("renamed"),
            ..LinkPatch::default()
        };
        let results = [
            db.create_link(&new_link(&mine, "new", "https://e.com", change))
                .await
                .map(drop),
            db.update_link(live.id, &patch, &change).await.map(drop),
            db.delete_link(live.id, &change).await.map(drop),
            db.restore_link(gone.id, &change).await.map(drop),
        ];
        let failed: Vec<usize> = (0..4).filter(|n| results[*n].is_err()).collect();
        assert_eq!(failed, failing, "{step}: {results:?}");
        let now_live = db.link(live.id).await.unwrap().unwrap();
        if failing.contains(&0) {
            assert_eq!(db.link_target("new").await.unwrap(), None, "{step}");
        }
        if failing.contains(&1) {
            assert_eq!(now_live.slug, "live", "{step}");
        }
        if failing.contains(&2) {
            assert_eq!(now_live.deleted_at, None, "{step}");
        }
        if failing.contains(&3) {
            assert!(
                db.link(gone.id)
                    .await
                    .unwrap()
                    .unwrap()
                    .deleted_at
                    .is_some(),
                "{step}"
            );
        }
    }
}

#[tokio::test]
async fn links_expire_and_are_disabled() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;

        // An expiry set on creation, in the link, the redirect lookup and
        // its first version.
        let made = db
            .create_link(&NewLink {
                expires_at: Some(NOW + 100),
                ..new_link(&mine, "go", "https://example.com", by(&ada, NOW))
            })
            .await
            .unwrap();
        assert_eq!((made.expires_at, made.disabled_at), (Some(NOW + 100), None));
        let found = db.link_target("go").await.unwrap().unwrap();
        assert_eq!(
            (found.expires_at, found.disabled_at),
            (Some(NOW + 100), None)
        );

        // A link can start disabled.
        let off = db
            .create_link(&NewLink {
                disabled_at: Some(NOW),
                ..new_link(&mine, "off", "https://example.com", by(&ada, NOW))
            })
            .await
            .unwrap();
        assert_eq!((off.expires_at, off.disabled_at), (None, Some(NOW)));

        // Fields left out stay as they are, including the expiry.
        let same = db
            .update_link(made.id, &LinkPatch::default(), &by(&ada, NOW + 1))
            .await
            .unwrap()
            .unwrap();
        assert_eq!((same.expires_at, same.disabled_at), (Some(NOW + 100), None));

        // Disabling records when; disabling again keeps the first time;
        // an expiry sent changes only the expiry.
        let off = LinkPatch {
            disabled: Some(true),
            ..LinkPatch::default()
        };
        let disabled = db
            .update_link(made.id, &off, &by(&ada, NOW + 2))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (disabled.expires_at, disabled.disabled_at),
            (Some(NOW + 100), Some(NOW + 2)),
            "{which}"
        );
        let again = db
            .update_link(made.id, &off, &by(&ada, NOW + 3))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(again.disabled_at, Some(NOW + 2), "{which}");
        let moved = db
            .update_link(
                made.id,
                &LinkPatch {
                    expires_at: Some(Some(NOW + 200)),
                    ..LinkPatch::default()
                },
                &by(&ada, NOW + 4),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (moved.expires_at, moved.disabled_at),
            (Some(NOW + 200), Some(NOW + 2)),
            "{which}"
        );

        // Enabling and clearing the expiry.
        let cleared = db
            .update_link(
                made.id,
                &LinkPatch {
                    expires_at: Some(None),
                    disabled: Some(false),
                    ..LinkPatch::default()
                },
                &by(&ada, NOW + 5),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (cleared.expires_at, cleared.disabled_at),
            (None, None),
            "{which}"
        );
        // Enabling a link that is enabled changes nothing.
        let on = db
            .update_link(
                made.id,
                &LinkPatch {
                    disabled: Some(false),
                    ..LinkPatch::default()
                },
                &by(&ada, NOW + 6),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(on.disabled_at, None, "{which}");

        // Every version kept both.
        let versions: Vec<(Option<i64>, Option<i64>)> = db
            .link_history(made.id)
            .await
            .unwrap()
            .iter()
            .map(|v| (v.expires_at, v.disabled_at))
            .collect();
        assert_eq!(
            versions,
            [
                (Some(NOW + 100), None),
                (Some(NOW + 100), None),
                (Some(NOW + 100), Some(NOW + 2)),
                (Some(NOW + 100), Some(NOW + 2)),
                (Some(NOW + 200), Some(NOW + 2)),
                (None, None),
                (None, None),
            ],
            "{which}"
        );
    }
}

#[tokio::test]
async fn links_are_mobile_only_or_not() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;

        // Off unless asked for, in the link and the redirect lookup.
        let plain = db
            .create_link(&new_link(
                &mine,
                "plain",
                "https://example.com",
                by(&ada, NOW),
            ))
            .await
            .unwrap();
        assert_eq!(plain.mobile_only, Flag(false), "{which}");
        let found = db.link_target("plain").await.unwrap().unwrap();
        assert_eq!(found.mobile_only, Flag(false), "{which}");

        let made = db
            .create_link(&NewLink {
                mobile_only: true,
                ..new_link(&mine, "app", "https://example.com", by(&ada, NOW))
            })
            .await
            .unwrap();
        assert_eq!(made.mobile_only, Flag(true), "{which}");
        let found = db.link_target("app").await.unwrap().unwrap();
        assert_eq!(found.mobile_only, Flag(true), "{which}");
        assert_eq!(
            db.link(made.id).await.unwrap().unwrap().mobile_only,
            Flag(true),
            "{which}"
        );
        let (listed, _) = db.list_links(mine.id, None, None, 10, 0).await.unwrap();
        let flags: Vec<bool> = listed.iter().map(|link| link.mobile_only.0).collect();
        assert_eq!(flags, [true, false], "{which}");
        let exported = db.workspace_links(mine.id).await.unwrap();
        let flags: Vec<bool> = exported.iter().map(|link| link.mobile_only.0).collect();
        assert_eq!(flags, [false, true], "{which}");

        // Left out it stays; sent, it is set.
        for (at, patch, expected) in [
            (1, None, true),
            (2, Some(false), false),
            (3, None, false),
            (4, Some(true), true),
        ] {
            let changed = db
                .update_link(
                    made.id,
                    &LinkPatch {
                        mobile_only: patch,
                        ..LinkPatch::default()
                    },
                    &by(&ada, NOW + at),
                )
                .await
                .unwrap()
                .unwrap();
            assert_eq!(changed.mobile_only, Flag(expected), "{which} {at}");
            assert_eq!(changed.updated_at, NOW + at, "{which} {at}");
            assert_eq!(changed.updated_by, Some(ada.id), "{which} {at}");
        }
        // The other link was not touched.
        assert_eq!(
            db.link(plain.id).await.unwrap().unwrap().mobile_only,
            Flag(false),
            "{which}"
        );

        // A deleted and restored link keeps it, and so does every version.
        assert!(db.delete_link(made.id, &by(&ada, NOW + 5)).await.unwrap());
        let back = db
            .restore_link(made.id, &by(&ada, NOW + 6))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(back.mobile_only, Flag(true), "{which}");
        let versions: Vec<bool> = db
            .link_history(made.id)
            .await
            .unwrap()
            .iter()
            .map(|version| version.mobile_only.0)
            .collect();
        assert_eq!(
            versions,
            [true, true, false, false, true, true, true],
            "{which}"
        );
    }
}

#[test]
fn flags_are_stored_as_numbers() {
    assert_eq!(Flag::from(0), Flag(false));
    assert_eq!(Flag::from(1), Flag(true));
    assert_eq!(Flag::from(2), Flag(true));
    assert_eq!(Flag::default(), Flag(false));
}
