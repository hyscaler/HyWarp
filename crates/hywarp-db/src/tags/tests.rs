// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::testkit::{self, TestDb};
use crate::{Link, LinkPatch, NewLink, NewUser, Role, User, Workspace};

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
    db.workspaces(user.id).await.unwrap().remove(0)
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| name.to_string()).collect()
}

async fn link(db: &Db, workspace: &Workspace, slug: &str, tags: &[&str], change: Change) -> Link {
    db.create_link(&NewLink {
        workspace_id: workspace.id,
        slug,
        target_url: "https://example.com",
        title: "",
        expires_at: None,
        disabled_at: None,
        mobile_only: false,
        tags: &names(tags),
        change,
    })
    .await
    .unwrap()
}

fn tag_names(tags: &[Tag]) -> Vec<&str> {
    tags.iter().map(|tag| tag.name.as_str()).collect()
}

#[tokio::test]
async fn tags_are_records() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let bob = user(db, "bob@example.com").await;
        let (mine, theirs) = (personal(db, &ada).await, personal(db, &bob).await);

        let promo = db
            .create_tag(mine.id, "Promo", &by(&ada, NOW))
            .await
            .unwrap();
        assert_eq!(
            promo,
            Tag {
                id: promo.id,
                workspace_id: mine.id,
                name: "Promo".into(),
                created_at: NOW,
                updated_at: NOW,
                created_by: Some(ada.id),
                updated_by: Some(ada.id),
                deleted_at: None,
                deleted_by: None,
                links: 0,
            },
            "{which}"
        );
        assert_eq!(db.tag(promo.id).await.unwrap(), Some(promo.clone()));
        assert_eq!(db.tag(-1).await.unwrap(), None);

        // Names are unique per workspace without regard to case.
        assert_eq!(
            db.create_tag(mine.id, "PROMO", &by(&ada, NOW)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        let other = db
            .create_tag(theirs.id, "promo", &by(&bob, NOW))
            .await
            .unwrap();
        assert_ne!(other.id, promo.id);
        db.create_tag(mine.id, "alpha", &by(&ada, NOW + 1))
            .await
            .unwrap();
        assert_eq!(
            tag_names(&db.list_tags(mine.id).await.unwrap()),
            ["alpha", "Promo"],
            "{which}"
        );
        assert_eq!(
            db.live_tag_named(mine.id, "pROMo")
                .await
                .unwrap()
                .map(|t| t.id),
            Some(promo.id)
        );
        assert_eq!(db.live_tag_named(mine.id, "none").await.unwrap(), None);
        assert_eq!(db.live_tag_named(theirs.id, "alpha").await.unwrap(), None);

        // Rename, to another case of itself too, and not onto another tag.
        let renamed = db
            .rename_tag(promo.id, "PROMO", &by(&bob, NOW + 2))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                renamed.name.as_str(),
                renamed.updated_at,
                renamed.updated_by
            ),
            ("PROMO", NOW + 2, Some(bob.id)),
            "{which}"
        );
        assert_eq!(
            db.rename_tag(promo.id, "ALPHA", &by(&ada, NOW + 3)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert_eq!(db.rename_tag(-1, "x", &by(&ada, NOW)).await.unwrap(), None);

        // Delete softly: the name is free until a restore.
        assert!(db.delete_tag(promo.id, &by(&ada, NOW + 4)).await.unwrap());
        assert!(!db.delete_tag(promo.id, &by(&ada, NOW + 5)).await.unwrap());
        assert_eq!(
            db.rename_tag(promo.id, "z", &by(&ada, NOW)).await.unwrap(),
            None
        );
        let gone = db.tag(promo.id).await.unwrap().unwrap();
        assert_eq!(
            (gone.deleted_at, gone.deleted_by),
            (Some(NOW + 4), Some(ada.id))
        );
        assert_eq!(tag_names(&db.list_tags(mine.id).await.unwrap()), ["alpha"]);
        assert_eq!(
            tag_names(&db.list_deleted_tags(mine.id).await.unwrap()),
            ["PROMO"]
        );
        assert_eq!(db.live_tag_named(mine.id, "promo").await.unwrap(), None);
        let taken = db
            .create_tag(mine.id, "promo", &by(&ada, NOW + 6))
            .await
            .unwrap();
        assert_eq!(
            db.restore_tag(promo.id, &by(&ada, NOW + 7)).await,
            Err(DbError::Conflict),
            "{which}"
        );
        assert!(db.delete_tag(taken.id, &by(&ada, NOW + 8)).await.unwrap());
        let back = db
            .restore_tag(promo.id, &by(&ada, NOW + 9))
            .await
            .unwrap()
            .unwrap();
        assert_eq!((back.deleted_at, back.deleted_by), (None, None), "{which}");
        assert_eq!(
            db.restore_tag(promo.id, &by(&ada, NOW + 10)).await.unwrap(),
            None
        );
        assert_eq!(db.restore_tag(-1, &by(&ada, NOW + 10)).await.unwrap(), None);

        // Every change kept a version.
        let history = db.tag_history(promo.id).await.unwrap();
        let kinds: Vec<(i64, &str, &str)> = history
            .iter()
            .map(|v| (v.version, v.change_type.as_str(), v.name.as_str()))
            .collect();
        assert_eq!(
            kinds,
            [
                (1, "created", "Promo"),
                (2, "updated", "PROMO"),
                (3, "deleted", "PROMO"),
                (4, "restored", "PROMO"),
            ],
            "{which}"
        );
        assert_eq!(history[1].changed_by, Some(bob.id));
        assert_eq!(history[1].changed_at, NOW + 2);
        assert!(db.tag_history(-1).await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn links_have_tags() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;
        let change = by(&ada, NOW);

        // Created with the link, in name order; the history keeps them.
        let launch = link(db, &mine, "launch", &["news", "Promo"], change).await;
        let plain = link(db, &mine, "plain", &[], change).await;
        let both = link(db, &mine, "both", &["promo", "Web"], change).await;
        assert_eq!(
            db.link_tag_names(launch.id).await.unwrap(),
            ["news", "Promo"],
            "{which}"
        );
        assert!(db.link_tag_names(plain.id).await.unwrap().is_empty());
        // The workspace's tag of that name is reused, in its spelling.
        assert_eq!(db.link_tag_names(both.id).await.unwrap(), ["Promo", "Web"]);
        assert_eq!(
            tag_names(&db.list_tags(mine.id).await.unwrap()),
            ["news", "Promo", "Web"],
            "{which}"
        );
        let counts: Vec<i64> = db
            .list_tags(mine.id)
            .await
            .unwrap()
            .iter()
            .map(|tag| tag.links)
            .collect();
        assert_eq!(counts, [1, 2, 1], "{which}");
        let version = &db.link_history(launch.id).await.unwrap()[0];
        assert_eq!(version.tags, "news\nPromo", "{which}");
        assert_eq!(db.link_history(plain.id).await.unwrap()[0].tags, "");
        // New tags are records with a version of their own.
        let news = db.live_tag_named(mine.id, "news").await.unwrap().unwrap();
        assert_eq!((news.created_by, news.created_at), (Some(ada.id), NOW));
        assert_eq!(db.tag_history(news.id).await.unwrap().len(), 1);

        // The list filters by tag, without regard to case, with search.
        let slugs =
            |links: Vec<Link>| -> Vec<String> { links.into_iter().map(|link| link.slug).collect() };
        let (found, total) = db
            .list_links(mine.id, None, Some("PROMO"), 10, 0)
            .await
            .unwrap();
        assert_eq!(
            (slugs(found), total),
            (names(&["both", "launch"]), 2),
            "{which}"
        );
        let (found, total) = db
            .list_links(mine.id, Some("lau"), Some(" promo "), 10, 0)
            .await
            .unwrap();
        assert_eq!((slugs(found), total), (names(&["launch"]), 1), "{which}");
        let (found, total) = db
            .list_links(mine.id, None, Some("promo"), 1, 1)
            .await
            .unwrap();
        assert_eq!((slugs(found), total), (names(&["launch"]), 2), "{which}");
        let (found, total) = db
            .list_links(mine.id, None, Some("none"), 10, 0)
            .await
            .unwrap();
        assert_eq!((found.len(), total), (0, 0), "{which}");
        let (found, total) = db.list_links(mine.id, None, Some(""), 10, 0).await.unwrap();
        assert_eq!((found.len(), total), (3, 3), "{which}");

        // One query names the tags of a whole page, by the IDs on it.
        let page_tags = db
            .tag_names_of(mine.id, &[both.id, plain.id, launch.id])
            .await
            .unwrap();
        assert_eq!(page_tags.len(), 2, "{which}");
        assert_eq!(page_tags[&launch.id], ["news", "Promo"]);
        assert_eq!(page_tags[&both.id], ["Promo", "Web"]);
        let page_tags = db.tag_names_of(mine.id, &[launch.id]).await.unwrap();
        assert_eq!(
            page_tags.keys().collect::<Vec<_>>(),
            [&launch.id],
            "{which}"
        );
        assert!(db.tag_names_of(mine.id, &[]).await.unwrap().is_empty());
        // Another workspace's tags are not named.
        assert!(
            db.tag_names_of(mine.id + 1000, &[launch.id])
                .await
                .unwrap()
                .is_empty()
        );

        // Updating replaces the set; leaving it out keeps it.
        let kept = db
            .update_link(
                launch.id,
                &LinkPatch {
                    title: Some("Launch"),
                    ..LinkPatch::default()
                },
                &by(&ada, NOW + 1),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(kept.title, "Launch");
        assert_eq!(
            db.link_tag_names(launch.id).await.unwrap(),
            ["news", "Promo"]
        );
        let new_set = names(&["Web", "fresh"]);
        db.update_link(
            launch.id,
            &LinkPatch {
                tags: Some(&new_set),
                ..LinkPatch::default()
            },
            &by(&ada, NOW + 2),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            db.link_tag_names(launch.id).await.unwrap(),
            ["fresh", "Web"]
        );
        db.update_link(
            launch.id,
            &LinkPatch {
                tags: Some(&[]),
                ..LinkPatch::default()
            },
            &by(&ada, NOW + 3),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(db.link_tag_names(launch.id).await.unwrap().is_empty());
        let history: Vec<String> = db
            .link_history(launch.id)
            .await
            .unwrap()
            .into_iter()
            .map(|version| version.tags)
            .collect();
        assert_eq!(
            history,
            ["news\nPromo", "news\nPromo", "fresh\nWeb", ""],
            "{which}"
        );
        // A deleted link cannot be given tags.
        assert!(db.delete_link(launch.id, &by(&ada, NOW + 4)).await.unwrap());
        let gone = link(db, &mine, "gone", &["Web", "zed"], by(&ada, NOW + 4)).await;
        assert!(db.delete_link(gone.id, &by(&ada, NOW + 4)).await.unwrap());
        let (deleted, _) = db.list_deleted_links(mine.id, 10, 0).await.unwrap();
        let ids: Vec<i64> = deleted.iter().map(|link| link.id).collect();
        let deleted_tags = db.tag_names_of(mine.id, &ids).await.unwrap();
        assert_eq!(deleted_tags.len(), 1, "{which}");
        assert_eq!(deleted_tags[&gone.id], ["Web", "zed"], "{which}");
        let late = names(&["late"]);
        assert_eq!(
            db.update_link(
                launch.id,
                &LinkPatch {
                    tags: Some(&late),
                    ..LinkPatch::default()
                },
                &by(&ada, NOW + 5),
            )
            .await
            .unwrap(),
            None
        );
        assert_eq!(db.live_tag_named(mine.id, "late").await.unwrap(), None);

        // Deleted links do not count, deleted tags are hidden from the
        // links, and come back with a restore.
        let tags = db.list_tags(mine.id).await.unwrap();
        let by_name = |name: &str| tags.iter().find(|tag| tag.name == name).unwrap().clone();
        assert_eq!(by_name("Promo").links, 1, "{which}");
        let promo = by_name("Promo");
        assert!(db.delete_tag(promo.id, &by(&ada, NOW + 6)).await.unwrap());
        assert_eq!(
            db.link_tag_names(both.id).await.unwrap(),
            ["Web"],
            "{which}"
        );
        let (found, _) = db
            .list_links(mine.id, None, Some("promo"), 10, 0)
            .await
            .unwrap();
        assert!(found.is_empty(), "{which}");
        db.restore_tag(promo.id, &by(&ada, NOW + 7)).await.unwrap();
        assert_eq!(db.link_tag_names(both.id).await.unwrap(), ["Promo", "Web"]);
        // A version after the tag is deleted keeps the visible tags only.
        db.delete_tag(promo.id, &by(&ada, NOW + 8)).await.unwrap();
        db.update_link(both.id, &LinkPatch::default(), &by(&ada, NOW + 9))
            .await
            .unwrap();
        let last = db.link_history(both.id).await.unwrap().pop().unwrap();
        assert_eq!(last.tags, "Web", "{which}");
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
    failed(db.tag(1).await.map(drop));
    failed(db.live_tag_named(mine.id, "a").await.map(drop));
    failed(db.list_tags(mine.id).await.map(drop));
    failed(db.list_deleted_tags(mine.id).await.map(drop));
    failed(db.create_tag(mine.id, "a", &change).await.map(drop));
    failed(db.rename_tag(1, "a", &change).await.map(drop));
    failed(db.delete_tag(1, &change).await.map(drop));
    failed(db.restore_tag(1, &change).await.map(drop));
    failed(db.tag_history(1).await.map(drop));
    failed(db.link_tag_names(1).await.map(drop));
    failed(db.tag_names_of(mine.id, &[1]).await.map(drop));
}

/// A page's tags are those of the links on it, even when links are
/// written between reading the page and naming its tags; links between
/// them that are not on the page are left out.
#[tokio::test]
async fn page_tags_follow_the_page_read() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;
        let change = by(&ada, NOW);
        let a = link(db, &mine, "a", &["x"], change).await;
        let b = link(db, &mine, "b", &["y"], change).await;
        let c = link(db, &mine, "c", &["z"], change).await;
        let (page, _) = db.list_links(mine.id, None, None, 1, 1).await.unwrap();
        assert_eq!(page, std::slice::from_ref(&b), "{which}");
        // Written in between: an offset read now would name `c`'s tags.
        link(db, &mine, "d", &["w"], change).await;
        let ids: Vec<i64> = page.iter().map(|link| link.id).collect();
        let tags = db.tag_names_of(mine.id, &ids).await.unwrap();
        assert_eq!(tags, HashMap::from([(b.id, names(&["y"]))]), "{which}");
        let tags = db.tag_names_of(mine.id, &[a.id, c.id]).await.unwrap();
        assert_eq!(
            tags,
            HashMap::from([(a.id, names(&["x"])), (c.id, names(&["z"]))]),
            "{which}"
        );
    }
}

async fn tag_id(db: &Db, workspace: &Workspace, name: &str) -> i64 {
    db.live_tag_named(workspace.id, name)
        .await
        .unwrap()
        .unwrap()
        .id
}

/// A link write reports the tags it created, and only those.
#[tokio::test]
async fn link_writes_report_the_tags_they_create() {
    for t in testkit::all().await {
        let db = &t.db;
        let which = label(&t);
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;
        let change = by(&ada, NOW);
        let old = link(db, &mine, "old", &["Kept"], change).await;
        let kept = db.live_tag_named(mine.id, "kept").await.unwrap().unwrap();
        let tags = names(&["kept", "New", "other"]);
        let (made, created) = db
            .create_link_and_tags(&NewLink {
                workspace_id: mine.id,
                slug: "made",
                target_url: "https://example.com",
                title: "",
                expires_at: None,
                disabled_at: None,
                mobile_only: false,
                tags: &tags,
                change,
            })
            .await
            .unwrap();
        assert_eq!(
            created,
            [
                tag_id(db, &mine, "new").await,
                tag_id(db, &mine, "other").await
            ],
            "{which}"
        );
        assert!(!created.contains(&kept.id));
        let (plain, none) = db
            .create_link_and_tags(&NewLink {
                workspace_id: mine.id,
                slug: "plain",
                target_url: "https://example.com",
                title: "",
                expires_at: None,
                disabled_at: None,
                mobile_only: false,
                tags: &[],
                change,
            })
            .await
            .unwrap();
        assert!(none.is_empty(), "{which}");
        let more = names(&["New", "Fresh"]);
        let (updated, created) = db
            .update_link_and_tags(
                made.id,
                &LinkPatch {
                    tags: Some(&more),
                    ..LinkPatch::default()
                },
                &change,
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.id, made.id);
        assert_eq!(created, [tag_id(db, &mine, "fresh").await], "{which}");
        let (_, created) = db
            .update_link_and_tags(
                plain.id,
                &LinkPatch {
                    title: Some("t"),
                    ..LinkPatch::default()
                },
                &change,
            )
            .await
            .unwrap()
            .unwrap();
        assert!(created.is_empty(), "{which}");
        assert_eq!(
            db.update_link_and_tags(-1, &LinkPatch::default(), &change)
                .await
                .unwrap(),
            None
        );
        assert_eq!(db.link_tag_names(old.id).await.unwrap(), ["Kept"]);
    }
}

/// A trigger that makes `event` fail.
fn fault(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
}

/// Each step of each tag write can fail; the write then fails as a whole.
#[tokio::test]
async fn tag_writes_fail_as_a_whole() {
    let poison = "CREATE TRIGGER f AFTER INSERT ON tags BEGIN \
                  UPDATE tags SET created_at = 'poison' WHERE id = NEW.id; END";
    // The step, its trigger, and which writes it fails: 0 create, 1 rename,
    // 2 delete, 3 restore.
    let steps: [(&str, &'static str, &[usize]); 6] = [
        ("insert", fault("BEFORE INSERT ON tags"), &[0]),
        ("read back", poison, &[0]),
        (
            "version",
            fault("BEFORE INSERT ON tags_history"),
            &[0, 1, 2, 3],
        ),
        ("rename", fault("BEFORE UPDATE OF name ON tags"), &[1]),
        (
            "delete",
            fault("BEFORE UPDATE OF deleted_at ON tags WHEN NEW.deleted_at IS NOT NULL"),
            &[2],
        ),
        (
            "restore",
            fault("BEFORE UPDATE OF deleted_at ON tags WHEN NEW.deleted_at IS NULL"),
            &[3],
        ),
    ];
    for (step, trigger, failing) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;
        let change = by(&ada, NOW);
        let live = db.create_tag(mine.id, "live", &change).await.unwrap();
        let gone = db.create_tag(mine.id, "gone", &change).await.unwrap();
        assert!(db.delete_tag(gone.id, &change).await.unwrap());
        db.execute_raw_for_tests(trigger).await;
        let results = [
            db.create_tag(mine.id, "new", &change).await.map(drop),
            db.rename_tag(live.id, "renamed", &change).await.map(drop),
            db.delete_tag(live.id, &change).await.map(drop),
            db.restore_tag(gone.id, &change).await.map(drop),
        ];
        let failed: Vec<usize> = (0..4).filter(|n| results[*n].is_err()).collect();
        assert_eq!(failed, failing, "{step}: {results:?}");
        let now_live = db.tag(live.id).await.unwrap().unwrap();
        if failing.contains(&1) {
            assert_eq!(now_live.name, "live", "{step}");
        }
        if failing.contains(&2) {
            assert_eq!(now_live.deleted_at, None, "{step}");
        }
        if failing.contains(&3) {
            assert!(db.tag(gone.id).await.unwrap().unwrap().deleted_at.is_some());
        }
    }
}

/// Each step of setting a link's tags can fail; the link write then fails
/// as a whole, with no half-made tags.
#[tokio::test]
async fn link_tag_writes_fail_as_a_whole() {
    // The step, its statement, and whether it fails creating a link with
    // tags and updating a link that has one.
    let steps: [(&str, &'static str, bool, bool); 6] = [
        (
            "tag lookup",
            "ALTER TABLE tags RENAME COLUMN deleted_at TO gone",
            true,
            true,
        ),
        ("tag insert", fault("BEFORE INSERT ON tags"), true, true),
        (
            "tag version",
            fault("BEFORE INSERT ON tags_history"),
            true,
            true,
        ),
        ("unset", fault("BEFORE DELETE ON link_tags"), false, true),
        ("set", fault("BEFORE INSERT ON link_tags"), true, true),
        (
            "link version",
            fault("BEFORE INSERT ON links_history"),
            true,
            true,
        ),
    ];
    for (step, statement, creating, updating) in steps {
        let t = testkit::sqlite().await;
        let db = &t.db;
        let ada = user(db, "ada@example.com").await;
        let mine = personal(db, &ada).await;
        let change = by(&ada, NOW);
        let existing = link(db, &mine, "existing", &["old"], change).await;
        db.execute_raw_for_tests(statement).await;
        let tags = names(&["old", "new"]);
        let created = db
            .create_link(&NewLink {
                workspace_id: mine.id,
                slug: "fresh",
                target_url: "https://example.com",
                title: "",
                expires_at: None,
                disabled_at: None,
                mobile_only: false,
                tags: &tags,
                change,
            })
            .await;
        assert_eq!(created.is_err(), creating, "{step}: {created:?}");
        if creating {
            assert_eq!(db.link_target("fresh").await.unwrap(), None, "{step}");
        }
        let updated = db
            .update_link(
                existing.id,
                &LinkPatch {
                    tags: Some(&tags),
                    ..LinkPatch::default()
                },
                &change,
            )
            .await;
        assert_eq!(updated.is_err(), updating, "{step}: {updated:?}");
    }
}

/// Finding the tag just made can fail, and so can reading it back.
#[tokio::test]
async fn a_new_tag_must_be_found() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    let ada = user(db, "ada@example.com").await;
    let mine = personal(db, &ada).await;
    db.execute_raw_for_tests("ALTER TABLE tags RENAME COLUMN deleted_at TO gone")
        .await;
    let created = db.create_tag(mine.id, "a", &by(&ada, NOW)).await;
    assert!(matches!(created, Err(DbError::Failed(_))), "{created:?}");
}

/// A link's version cannot be kept without its tag names.
#[tokio::test]
async fn a_version_needs_the_tag_names() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    let ada = user(db, "ada@example.com").await;
    let mine = personal(db, &ada).await;
    let change = by(&ada, NOW);
    db.execute_raw_for_tests("DROP TABLE link_tags").await;
    let created = db
        .create_link(&NewLink {
            workspace_id: mine.id,
            slug: "a",
            target_url: "https://example.com",
            title: "",
            expires_at: None,
            disabled_at: None,
            mobile_only: false,
            tags: &[],
            change,
        })
        .await;
    assert!(matches!(created, Err(DbError::Failed(_))), "{created:?}");
}

/// Setting tags needs the link's workspace.
#[tokio::test]
async fn setting_tags_needs_the_workspace() {
    let t = testkit::sqlite().await;
    let db = &t.db;
    let ada = user(db, "ada@example.com").await;
    let mine = personal(db, &ada).await;
    let change = by(&ada, NOW);
    let made = link(db, &mine, "a", &[], change).await;
    db.execute_raw_for_tests("ALTER TABLE links RENAME COLUMN workspace_id TO ws")
        .await;
    let tags = names(&["x"]);
    let updated = db
        .update_link(
            made.id,
            &LinkPatch {
                tags: Some(&tags),
                ..LinkPatch::default()
            },
            &change,
        )
        .await;
    assert!(matches!(updated, Err(DbError::Failed(_))), "{updated:?}");
}
