// SPDX-License-Identifier: AGPL-3.0-or-later

//! Tags of a workspace and of its links.

use super::links::{create, link, organization, personal};
use super::*;

fn tags_path(workspace: i64) -> String {
    format!("/api/v1/workspaces/{workspace}/tags")
}

async fn make_tag(client: &mut Client, workspace: i64, name: &str) -> Answer {
    client
        .call(
            Method::POST,
            &tags_path(workspace),
            Some(json!({ "name": name })),
        )
        .await
}

/// The names of the tags a link JSON has.
fn names(json: &Value) -> Vec<String> {
    json["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap().to_string())
        .collect()
}

async fn tag_list(client: &mut Client, path: &str) -> Vec<String> {
    let answer = client.call(Method::GET, path, None).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    answer.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag["name"].as_str().unwrap().to_string())
        .collect()
}

/// Every engine: creating, renaming, deleting and restoring tags, and what
/// each organization role may do with them.
#[tokio::test]
async fn tags_round_trip() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut owner, owner_user) = world.signed_in("owner@example.com", Role::Member).await;
        let (mut admin, admin_user) = world.signed_in("admin@example.com", Role::Member).await;
        let (mut member, member_user) = world.signed_in("member@example.com", Role::Member).await;
        let (mut viewer, viewer_user) = world.signed_in("viewer@example.com", Role::Member).await;
        let (mut outsider, _) = world.signed_in("out@example.com", Role::Admin).await;
        let acme = organization(
            &world,
            &[
                (&owner_user, "owner"),
                (&admin_user, "admin"),
                (&member_user, "member"),
                (&viewer_user, "viewer"),
            ],
        )
        .await;
        let path = tags_path(acme);

        // Members create, viewers do not.
        let made = make_tag(&mut member, acme, " Promo ").await;
        assert_eq!(
            made.status,
            StatusCode::CREATED,
            "{which}: {:?}",
            made.json()
        );
        let promo = made.json();
        assert_eq!(promo["name"], "Promo");
        assert_eq!(promo["workspace_id"], acme);
        assert_eq!(promo["created_by"], member_user.id);
        assert_eq!(promo["links"], 0);
        assert_eq!(promo["deleted_at"], Value::Null);
        let id = promo["id"].as_i64().unwrap();
        let denied = make_tag(&mut viewer, acme, "x").await;
        assert_eq!(
            problem(&denied, StatusCode::FORBIDDEN)["detail"],
            "Viewers cannot create tags."
        );
        make_tag(&mut admin, acme, "alpha").await;

        // Names are checked, and unique without regard to case.
        for bad in ["", "   ", "a\nb", &"x".repeat(33)] {
            let answer = make_tag(&mut member, acme, bad).await;
            let errors = &problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
            assert!(
                errors["name"]
                    .as_str()
                    .unwrap()
                    .starts_with("must be 1 to 32"),
                "{which}: {bad:?}"
            );
        }
        let clash = make_tag(&mut member, acme, "PROMO").await;
        let errors = &problem(&clash, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
        assert_eq!(errors["name"], "is taken, choose another");

        // Everyone in the workspace reads, outsiders get 404.
        for client in [&mut owner, &mut admin, &mut member, &mut viewer] {
            assert_eq!(tag_list(client, &path).await, ["alpha", "Promo"], "{which}");
        }
        problem(
            &outsider.call(Method::GET, &path, None).await,
            StatusCode::NOT_FOUND,
        );
        problem(
            &make_tag(&mut outsider, acme, "x").await,
            StatusCode::NOT_FOUND,
        );
        let tag_path = format!("/api/v1/tags/{id}");
        for (method, path, body) in [
            (Method::PATCH, tag_path.clone(), Some(json!({"name": "x"}))),
            (Method::DELETE, tag_path.clone(), None),
            (Method::GET, format!("{tag_path}/history"), None),
            (Method::GET, format!("{}/deleted", tags_path(acme)), None),
        ] {
            problem(
                &outsider.call(method, &path, body).await,
                StatusCode::NOT_FOUND,
            );
        }

        // Only admins and owners rename, delete and restore, and see the
        // deleted ones.
        for client in [&mut member, &mut viewer] {
            for (method, path, body) in [
                (Method::PATCH, tag_path.clone(), Some(json!({"name": "x"}))),
                (Method::DELETE, tag_path.clone(), None),
                (Method::GET, format!("{}/deleted", tags_path(acme)), None),
            ] {
                problem(
                    &client.call(method, &path, body).await,
                    StatusCode::FORBIDDEN,
                );
            }
        }
        let renamed = admin
            .call(Method::PATCH, &tag_path, Some(json!({"name": "PROMO"})))
            .await;
        assert_eq!(
            renamed.status,
            StatusCode::OK,
            "{which}: {:?}",
            renamed.json()
        );
        assert_eq!(renamed.json()["name"], "PROMO");
        assert_eq!(renamed.json()["updated_by"], admin_user.id);
        let clash = admin
            .call(Method::PATCH, &tag_path, Some(json!({"name": "ALPHA"})))
            .await;
        problem(&clash, StatusCode::UNPROCESSABLE_ENTITY);
        let bad = admin
            .call(Method::PATCH, &tag_path, Some(json!({"name": " "})))
            .await;
        problem(&bad, StatusCode::UNPROCESSABLE_ENTITY);

        let deleted = owner.call(Method::DELETE, &tag_path, None).await;
        assert_eq!(deleted.status, StatusCode::NO_CONTENT);
        for (method, body) in [
            (Method::PATCH, Some(json!({"name": "x"}))),
            (Method::DELETE, None),
        ] {
            problem(
                &admin.call(method, &tag_path, body).await,
                StatusCode::NOT_FOUND,
            );
        }
        assert_eq!(tag_list(&mut member, &path).await, ["alpha"], "{which}");
        let deleted_path = format!("{path}/deleted");
        assert_eq!(tag_list(&mut admin, &deleted_path).await, ["PROMO"]);
        let listed = admin.call(Method::GET, &deleted_path, None).await.json();
        assert_eq!(listed["items"][0]["deleted_by"], owner_user.id);

        // A restore needs the name to be free, and is for admins.
        let restore_path = format!("{tag_path}/restore");
        problem(
            &member.call(Method::POST, &restore_path, None).await,
            StatusCode::FORBIDDEN,
        );
        let taken = make_tag(&mut member, acme, "promo").await.json();
        problem(
            &admin.call(Method::POST, &restore_path, None).await,
            StatusCode::CONFLICT,
        );
        let taken_path = format!("/api/v1/tags/{}", taken["id"]);
        admin.call(Method::DELETE, &taken_path, None).await;
        let restored = admin.call(Method::POST, &restore_path, None).await;
        assert_eq!(
            restored.status,
            StatusCode::OK,
            "{which}: {:?}",
            restored.json()
        );
        assert_eq!(restored.json()["deleted_at"], Value::Null);
        problem(
            &admin.call(Method::POST, &restore_path, None).await,
            StatusCode::NOT_FOUND,
        );

        // Every change has a version, for every member.
        let history = viewer
            .call(Method::GET, &format!("{tag_path}/history"), None)
            .await;
        let history = history.json();
        let changes: Vec<&str> = history["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|version| version["change"].as_str().unwrap())
            .collect();
        assert_eq!(changes, ["created", "updated", "deleted", "restored"]);
        assert_eq!(history["items"][0]["name"], "Promo");
        assert_eq!(history["items"][0]["changed_by"], member_user.id);
        problem(
            &viewer
                .call(Method::GET, "/api/v1/tags/999/history", None)
                .await,
            StatusCode::NOT_FOUND,
        );

        // Recorded in the audit log.
        let audit = outsider
            .call(Method::GET, "/api/v1/audit", None)
            .await
            .json();
        let actions: Vec<&str> = audit["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| event["action"].as_str().unwrap())
            .collect();
        for action in ["tag.created", "tag.updated", "tag.deleted", "tag.restored"] {
            assert!(actions.contains(&action), "{which} {action}: {actions:?}");
        }
    }
}

/// Every engine: tags on links, by name.
#[tokio::test]
async fn links_have_tags() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let links_path = format!("/api/v1/workspaces/{mine}/links");

        // Created with the link: new names make tags, others are reused
        // without regard to case, and a link has each once.
        make_tag(&mut ada, mine, "Promo").await;
        let made = create(
            &mut ada,
            mine,
            json!({
                "slug": "launch",
                "target_url": "https://example.com/launch",
                "tags": [" news ", "promo", "PROMO", "News"],
            }),
        )
        .await;
        assert_eq!(
            made.status,
            StatusCode::CREATED,
            "{which}: {:?}",
            made.json()
        );
        assert_eq!(names(&made.json()), ["news", "Promo"], "{which}");
        let id = made.json()["id"].as_i64().unwrap();
        let plain = link(&mut ada, mine, "plain").await;
        let plain_json = ada
            .call(Method::GET, &format!("/api/v1/links/{plain}"), None)
            .await
            .json();
        assert_eq!(plain_json["tags"], json!([]));
        assert_eq!(
            tag_list(&mut ada, &tags_path(mine)).await,
            ["news", "Promo"],
            "{which}"
        );
        let counts = ada.call(Method::GET, &tags_path(mine), None).await.json();
        assert_eq!(counts["items"][0]["links"], 1);

        // The list shows them and filters by one.
        let listed = ada.call(Method::GET, &links_path, None).await.json();
        assert_eq!(listed["total"], 2);
        assert_eq!(names(&listed["items"][1]), ["news", "Promo"]);
        assert_eq!(names(&listed["items"][0]), Vec::<String>::new());
        for (query, total) in [
            ("tag=promo", 1),
            ("tag=PROMO&q=launch", 1),
            ("tag=promo&q=plain", 0),
            ("tag=unknown", 0),
            ("tag=", 2),
        ] {
            let found = ada
                .call(Method::GET, &format!("{links_path}?{query}"), None)
                .await
                .json();
            assert_eq!(found["total"], total, "{which}: {query}");
        }

        // Updating replaces the set, creating tags it needs; leaving
        // `tags` out or sending `null` keeps it.
        let link_path = format!("/api/v1/links/{id}");
        let kept = ada
            .call(
                Method::PATCH,
                &link_path,
                Some(json!({"title": "Launch", "tags": null})),
            )
            .await;
        assert_eq!(names(&kept.json()), ["news", "Promo"], "{which}");
        let replaced = ada
            .call(
                Method::PATCH,
                &link_path,
                Some(json!({"tags": ["Web", "promo"]})),
            )
            .await;
        assert_eq!(
            replaced.status,
            StatusCode::OK,
            "{which}: {:?}",
            replaced.json()
        );
        assert_eq!(names(&replaced.json()), ["Promo", "Web"], "{which}");
        let cleared = ada
            .call(Method::PATCH, &link_path, Some(json!({"tags": []})))
            .await;
        assert_eq!(names(&cleared.json()), Vec::<String>::new());
        ada.call(Method::PATCH, &link_path, Some(json!({"tags": ["Web"]})))
            .await;
        let one = ada.call(Method::GET, &link_path, None).await.json();
        assert_eq!(names(&one), ["Web"]);

        // Bad tags are refused, and change nothing.
        let too_many: Vec<String> = (0..11).map(|n| format!("t{n}")).collect();
        for tags in [json!(["ok", ""]), json!(too_many), json!(["a\tb"])] {
            let answer = ada
                .call(Method::PATCH, &link_path, Some(json!({ "tags": tags })))
                .await;
            let errors = &problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
            assert!(errors["tags"].is_string(), "{which}: {errors}");
            let answer = create(
                &mut ada,
                mine,
                json!({"slug": "bad", "target_url": "https://e.com", "tags": tags}),
            )
            .await;
            problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
        }
        assert_eq!(
            names(&ada.call(Method::GET, &link_path, None).await.json()),
            ["Web"]
        );

        // The history keeps the set of each version.
        let history = ada
            .call(Method::GET, &format!("{link_path}/history"), None)
            .await
            .json();
        let sets: Vec<Vec<String>> = history["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(names)
            .collect();
        assert_eq!(
            sets,
            [
                vec!["news", "Promo"],
                vec!["news", "Promo"],
                vec!["Promo", "Web"],
                vec![],
                vec!["Web"],
            ],
            "{which}"
        );

        // A deleted tag leaves its links, and returns with a restore; a
        // deleted link keeps its tags.
        let web = ada.call(Method::GET, &tags_path(mine), None).await.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tag| tag["name"] == "Web")
            .unwrap()["id"]
            .as_i64()
            .unwrap();
        assert_eq!(
            ada.call(Method::DELETE, &format!("/api/v1/tags/{web}"), None)
                .await
                .status,
            StatusCode::NO_CONTENT
        );
        assert!(names(&ada.call(Method::GET, &link_path, None).await.json()).is_empty());
        ada.call(Method::POST, &format!("/api/v1/tags/{web}/restore"), None)
            .await;
        assert_eq!(
            names(&ada.call(Method::GET, &link_path, None).await.json()),
            ["Web"]
        );
        ada.call(Method::DELETE, &link_path, None).await;
        let deleted = ada
            .call(Method::GET, &format!("{links_path}/deleted"), None)
            .await
            .json();
        assert_eq!(names(&deleted["items"][0]), ["Web"], "{which}");
        let restored = ada
            .call(Method::POST, &format!("{link_path}/restore"), None)
            .await;
        assert_eq!(names(&restored.json()), ["Web"]);

        // New tags made along the way are in the audit log.
        let (mut admin, _) = world.signed_in("root@example.com", Role::Admin).await;
        let audit = admin.call(Method::GET, "/api/v1/audit", None).await.json();
        let created = audit["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["action"] == "tag.created")
            .count();
        // Promo, news and Web, once each.
        assert_eq!(created, 3, "{which}: {audit}");
    }
}

/// A viewer cannot attach tags, and a member only changes their own links.
#[tokio::test]
async fn tags_follow_link_permissions() {
    let world = World::new().await;
    let (mut member, member_user) = world.signed_in("member@example.com", Role::Member).await;
    let (mut other, other_user) = world.signed_in("other@example.com", Role::Member).await;
    let (mut viewer, viewer_user) = world.signed_in("viewer@example.com", Role::Member).await;
    let acme = organization(
        &world,
        &[
            (&member_user, "member"),
            (&other_user, "member"),
            (&viewer_user, "viewer"),
        ],
    )
    .await;
    let made = create(
        &mut member,
        acme,
        json!({"slug": "mine", "target_url": "https://e.com", "tags": ["a"]}),
    )
    .await;
    let id = made.json()["id"].as_i64().unwrap();
    let body = Some(json!({"tags": ["b"]}));
    for client in [&mut other, &mut viewer] {
        problem(
            &client
                .call(Method::PATCH, &format!("/api/v1/links/{id}"), body.clone())
                .await,
            StatusCode::FORBIDDEN,
        );
    }
    let denied = create(
        &mut viewer,
        acme,
        json!({"target_url": "https://e.com", "tags": ["new"]}),
    )
    .await;
    problem(&denied, StatusCode::FORBIDDEN);
    assert_eq!(
        tag_list(&mut viewer, &tags_path(acme)).await,
        ["a"],
        "a refused write makes no tags"
    );
}

#[tokio::test]
async fn tag_faults() {
    const DROP_LINK_TAGS: &str = "DROP TABLE link_tags";
    const DROP_TAGS_HISTORY: &str = "DROP TABLE tags_history";
    const POISON_TAGS: &str = "UPDATE tags SET created_at = 'poison'";
    const FAIL_INSERTS: &str =
        "CREATE TRIGGER f BEFORE INSERT ON tags BEGIN SELECT RAISE(ABORT, 'fault'); END";
    const FAIL_UPDATES: &str =
        "CREATE TRIGGER f BEFORE UPDATE ON tags BEGIN SELECT RAISE(ABORT, 'fault'); END";
    const IGNORE_UPDATES: &str =
        "CREATE TRIGGER f BEFORE UPDATE ON tags BEGIN SELECT RAISE(IGNORE); END";
    const DROP_MEMBERS: &str = "DROP TABLE workspace_members";
    // The fault, then the call, and what it answers. `{w}` is the
    // workspace, `{t}` a live tag, `{d}` a deleted tag, `{l}` a link.
    let cases: [(&str, Method, &str, Option<Value>, StatusCode); 19] = [
        (
            DROP_MEMBERS,
            Method::GET,
            "/api/v1/workspaces/{w}/tags",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_MEMBERS,
            Method::PATCH,
            "/api/v1/tags/{t}",
            Some(json!({"name": "x"})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_MEMBERS,
            Method::GET,
            "/api/v1/tags/{t}/history",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_TAGS,
            Method::GET,
            "/api/v1/workspaces/{w}/tags",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_TAGS,
            Method::GET,
            "/api/v1/workspaces/{w}/tags/deleted",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_TAGS,
            Method::PATCH,
            "/api/v1/tags/{t}",
            Some(json!({"name": "x"})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_TAGS,
            Method::DELETE,
            "/api/v1/tags/{t}",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_TAGS,
            Method::POST,
            "/api/v1/tags/{d}/restore",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            POISON_TAGS,
            Method::GET,
            "/api/v1/tags/{t}/history",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_TAGS_HISTORY,
            Method::GET,
            "/api/v1/tags/{t}/history",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            FAIL_INSERTS,
            Method::POST,
            "/api/v1/workspaces/{w}/tags",
            Some(json!({"name": "x"})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            FAIL_UPDATES,
            Method::PATCH,
            "/api/v1/tags/{t}",
            Some(json!({"name": "x"})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            FAIL_UPDATES,
            Method::DELETE,
            "/api/v1/tags/{t}",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            FAIL_UPDATES,
            Method::POST,
            "/api/v1/tags/{d}/restore",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_LINK_TAGS,
            Method::GET,
            "/api/v1/links/{l}",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_LINK_TAGS,
            Method::GET,
            "/api/v1/workspaces/{w}/links",
            None,
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_LINK_TAGS,
            Method::POST,
            "/api/v1/workspaces/{w}/links",
            Some(json!({"target_url": "https://e.com", "tags": ["x"]})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_LINK_TAGS,
            Method::PATCH,
            "/api/v1/links/{l}",
            Some(json!({"tags": ["x"]})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        (
            DROP_TAGS_HISTORY,
            Method::POST,
            "/api/v1/workspaces/{w}/links",
            Some(json!({"target_url": "https://e.com", "tags": ["x"]})),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];
    let ignored: [(Method, &str, Option<Value>); 3] = [
        (
            Method::PATCH,
            "/api/v1/tags/{t}",
            Some(json!({"name": "x"})),
        ),
        (Method::DELETE, "/api/v1/tags/{t}", None),
        (Method::POST, "/api/v1/tags/{d}/restore", None),
    ];
    let runs =
        cases
            .into_iter()
            .chain(ignored.into_iter().map(|(method, path, body)| {
                (IGNORE_UPDATES, method, path, body, StatusCode::NOT_FOUND)
            }));
    for (fault, method, path, body, status) in runs {
        let world = World::new().await;
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let live = make_tag(&mut ada, mine, "live").await.json()["id"]
            .as_i64()
            .unwrap();
        let gone = make_tag(&mut ada, mine, "gone").await.json()["id"]
            .as_i64()
            .unwrap();
        ada.call(Method::DELETE, &format!("/api/v1/tags/{gone}"), None)
            .await;
        let a_link = link(&mut ada, mine, "a-link").await;
        world.t.db.execute_raw_for_tests(fault).await;
        let path = path
            .replace("{w}", &mine.to_string())
            .replace("{t}", &live.to_string())
            .replace("{d}", &gone.to_string())
            .replace("{l}", &a_link.to_string());
        let answer = ada.call(method.clone(), &path, body).await;
        assert_eq!(answer.status, status, "{fault}: {method} {path}");
    }
}

/// Reading the tag names for a response can fail after the write it
/// answers has been made.
#[tokio::test]
async fn tag_names_that_cannot_be_read() {
    const POISON_NAMES: &str = "UPDATE tags SET name = x'ff'";
    // Poisons the names once a version of any link is kept: the version
    // reads the names before it, the response after it.
    const POISON_AT_VERSION: &str = "CREATE TRIGGER f AFTER INSERT ON links_history \
         BEGIN UPDATE tags SET name = x'ff'; END";
    let cases: [(&str, Method, &str, Option<Value>); 5] = [
        (
            POISON_NAMES,
            Method::GET,
            "/api/v1/workspaces/{w}/links",
            None,
        ),
        (
            POISON_NAMES,
            Method::GET,
            "/api/v1/workspaces/{w}/links/deleted",
            None,
        ),
        (
            POISON_AT_VERSION,
            Method::POST,
            "/api/v1/workspaces/{w}/links",
            Some(json!({"target_url": "https://e.com", "tags": ["one"]})),
        ),
        (
            POISON_AT_VERSION,
            Method::PATCH,
            "/api/v1/links/{l}",
            Some(json!({"title": "x"})),
        ),
        (
            POISON_AT_VERSION,
            Method::POST,
            "/api/v1/links/{d}/restore",
            None,
        ),
    ];
    for (fault, method, path, body) in cases {
        let world = World::new().await;
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let tagged =
            |slug: &str| json!({"slug": slug, "target_url": "https://e.com", "tags": ["one"]});
        let live = create(&mut ada, mine, tagged("live")).await.json()["id"]
            .as_i64()
            .unwrap();
        let gone = create(&mut ada, mine, tagged("gone")).await.json()["id"]
            .as_i64()
            .unwrap();
        ada.call(Method::DELETE, &format!("/api/v1/links/{gone}"), None)
            .await;
        world.t.db.execute_raw_for_tests(fault).await;
        let path = path
            .replace("{w}", &mine.to_string())
            .replace("{l}", &live.to_string())
            .replace("{d}", &gone.to_string());
        let answer = ada.call(method.clone(), &path, body).await;
        assert_eq!(
            answer.status,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{fault}: {method} {path}: {:?}",
            answer.json()
        );
    }
}

/// Tags named on a link never get around the abuse controls: a blocked
/// destination or a taken down link makes no tag.
#[tokio::test]
async fn tags_do_not_get_around_abuse_controls() {
    let world = World::new().await;
    let (mut admin, _) = world.signed_in("root@example.com", Role::Admin).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let blocked = admin
        .call(
            Method::POST,
            "/api/v1/admin/blocked-hosts",
            Some(json!({"pattern": "evil.example"})),
        )
        .await;
    assert_eq!(blocked.status, StatusCode::CREATED, "{:?}", blocked.json());

    // A blocked destination: no link and no tag, on create and on update.
    let refused = create(
        &mut ada,
        mine,
        json!({"slug": "bad", "target_url": "https://evil.example/x", "tags": ["sneaky"]}),
    )
    .await;
    problem(&refused, StatusCode::UNPROCESSABLE_ENTITY);
    let id = link(&mut ada, mine, "fine").await;
    let refused = ada
        .call(
            Method::PATCH,
            &format!("/api/v1/links/{id}"),
            Some(json!({"target_url": "https://evil.example/y", "tags": ["sneaky"]})),
        )
        .await;
    problem(&refused, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(tag_list(&mut ada, &tags_path(mine)).await.is_empty());

    // A taken down link keeps its tags until the takedown is lifted.
    ada.call(
        Method::PATCH,
        &format!("/api/v1/links/{id}"),
        Some(json!({"tags": ["kept"]})),
    )
    .await;
    let down = admin
        .call(
            Method::POST,
            "/api/v1/admin/takedowns",
            Some(json!({"slug": "fine", "reason": "phishing"})),
        )
        .await;
    assert_eq!(down.status, StatusCode::CREATED, "{:?}", down.json());
    let refused = ada
        .call(
            Method::PATCH,
            &format!("/api/v1/links/{id}"),
            Some(json!({"tags": ["late"]})),
        )
        .await;
    problem(&refused, StatusCode::CONFLICT);
    assert_eq!(tag_list(&mut ada, &tags_path(mine)).await, ["kept"]);
    let one = ada
        .call(Method::GET, &format!("/api/v1/links/{id}"), None)
        .await
        .json();
    assert_eq!(names(&one), ["kept"]);
}
