// SPDX-License-Identifier: AGPL-3.0-or-later

//! A workspace's links as CSV: the export and the import.

use super::links::{create, link, organization, personal};
use super::*;

fn path(workspace: i64) -> String {
    format!("/api/v1/workspaces/{workspace}/links.csv")
}

async fn export(client: &mut Client, workspace: i64) -> Answer {
    client.call(Method::GET, &path(workspace), None).await
}

async fn import_bytes(client: &mut Client, workspace: i64, bytes: Vec<u8>) -> Answer {
    client
        .send(
            Method::POST,
            &path(workspace),
            Some(("text/csv", bytes)),
            &[],
        )
        .await
}

async fn import(client: &mut Client, workspace: i64, text: &str) -> Answer {
    import_bytes(client, workspace, text.as_bytes().to_vec()).await
}

/// The slugs of a workspace's live links, oldest first.
async fn slugs(world: &World, workspace: i64) -> Vec<String> {
    world
        .t
        .db
        .workspace_links(workspace)
        .await
        .unwrap()
        .into_iter()
        .map(|link| link.slug)
        .collect()
}

/// The `rows` of a `422`, as `(row, column, message)`.
fn rows(answer: &Answer) -> Vec<(i64, Option<String>, String)> {
    let json = problem(answer, StatusCode::UNPROCESSABLE_ENTITY);
    json["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["row"].as_i64().unwrap(),
                row["column"].as_str().map(str::to_string),
                row["message"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn row(row: i64, column: Option<&str>, message: &str) -> (i64, Option<String>, String) {
    (row, column.map(str::to_string), message.to_string())
}

/// The export holds the live links with formulas guarded, and reads back
/// as the same links, on every engine.
#[tokio::test]
async fn links_go_out_and_back_in() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let made = create(
            &mut ada,
            mine,
            json!({"slug": "launch", "target_url": "https://e.com/?a=1,2", "title": "=cmd|' /C calc'!A0",
                   "expires_at": START + 1000}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        world.clock.advance(1);
        let made = create(
            &mut ada,
            mine,
            json!({"slug": "-off", "target_url": "https://e.com/off", "title": "Say \"hi\"", "disabled": true}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        let gone = link(&mut ada, mine, "gone").await;
        ada.call(Method::DELETE, &format!("/api/v1/links/{gone}"), None)
            .await;

        let answer = export(&mut ada, mine).await;
        assert_eq!(answer.status, StatusCode::OK, "{which}");
        assert_eq!(
            answer.header(header::CONTENT_TYPE),
            "text/csv; charset=utf-8"
        );
        assert_eq!(
            answer.header(header::CONTENT_DISPOSITION),
            "attachment; filename=\"links.csv\""
        );
        assert_eq!(answer.header(header::CACHE_CONTROL), "no-store");
        assert_eq!(answer.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        let text = String::from_utf8(answer.bytes.clone()).unwrap();
        assert_eq!(
            text,
            "\u{feff}slug,target_url,title,expires_at,disabled,status,created_at,tags,mobile_only\r\n\
             launch,\"https://e.com/?a=1,2\",'=cmd|' /C calc'!A0,2023-11-14T22:30:00Z,false,active,2023-11-14T22:13:20Z,,false\r\n\
             '-off,https://e.com/off,\"Say \"\"hi\"\"\",,true,disabled,2023-11-14T22:13:21Z,,false\r\n",
            "{which}"
        );

        // Deleted, the links come back from the file as they were.
        let ids: Vec<i64> = world
            .t
            .db
            .workspace_links(mine)
            .await
            .unwrap()
            .iter()
            .map(|link| link.id)
            .collect();
        for id in ids {
            ada.call(Method::DELETE, &format!("/api/v1/links/{id}"), None)
                .await;
        }
        let answer = import(&mut ada, mine, &text).await;
        assert_eq!(
            answer.status,
            StatusCode::CREATED,
            "{which}: {:?}",
            answer.json()
        );
        assert_eq!(answer.json(), json!({"created": 2}), "{which}");
        let back = world.t.db.workspace_links(mine).await.unwrap();
        type Fields<'a> = (&'a str, &'a str, &'a str, Option<i64>, bool);
        let back: Vec<Fields> = back
            .iter()
            .map(|link| {
                (
                    link.slug.as_str(),
                    link.target_url.as_str(),
                    link.title.as_str(),
                    link.expires_at,
                    link.disabled_at.is_some(),
                )
            })
            .collect();
        assert_eq!(
            back,
            [
                (
                    "launch",
                    "https://e.com/?a=1,2",
                    "=cmd|' /C calc'!A0",
                    Some(START + 1000),
                    false
                ),
                ("-off", "https://e.com/off", "Say \"hi\"", None, true),
            ],
            "{which}"
        );
        // Exported again, only the creation time has moved: it is now.
        let again = export(&mut ada, mine).await;
        assert_eq!(
            String::from_utf8(again.bytes).unwrap(),
            text.replace("22:13:20Z", "22:13:21Z"),
            "{which}"
        );
    }
}

/// The names of a link's live tags, by name.
async fn tag_names(world: &World, slug: &str) -> Vec<String> {
    let link = world.t.db.link_target(slug).await.unwrap().unwrap();
    world.t.db.link_tag_names(link.id).await.unwrap()
}

/// The `tag.created` audit events, oldest first, as their targets.
async fn tags_created(world: &World) -> Vec<String> {
    let (events, _) = world.t.db.list_events(100, 0).await.unwrap();
    events
        .iter()
        .rev()
        .filter(|event| event.action == "tag.created")
        .map(|event| event.target.clone().unwrap())
        .collect()
}

/// Tags go out one name per line of their cell, a separator no tag name
/// can hold, and come back to the same links, on every engine. Tags the
/// workspace has are reused; new ones are created once and audited.
#[tokio::test]
async fn tags_go_out_and_back_in() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let tags = json!(["Promo", "launch, 2030; \"q4\"", "=sum(A1)", "Größe"]);
        let made = create(
            &mut ada,
            mine,
            json!({"slug": "a", "target_url": "https://e.com/a", "tags": tags}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        link(&mut ada, mine, "b").await;
        let text = String::from_utf8(export(&mut ada, mine).await.bytes).unwrap();
        assert!(
            text.ends_with(
                ",active,2023-11-14T22:13:20Z,\"'=sum(A1)\nGröße\nlaunch, 2030; \"\"q4\"\"\nPromo\",false\r\n\
                 b,https://example.com/x,,,false,active,2023-11-14T22:13:20Z,,false\r\n"
            ),
            "{which}: {text:?}"
        );
        let before = tags_created(&world).await;
        assert_eq!(before.len(), 4, "{which}");

        for slug in ["a", "b"] {
            let id = world.t.db.link_target(slug).await.unwrap().unwrap().id;
            ada.call(Method::DELETE, &format!("/api/v1/links/{id}"), None)
                .await;
        }
        let answer = import(&mut ada, mine, &text).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{which}");
        assert_eq!(
            tag_names(&world, "a").await,
            ["=sum(A1)", "Größe", "launch, 2030; \"q4\"", "Promo"],
            "{which}"
        );
        assert!(tag_names(&world, "b").await.is_empty(), "{which}");
        // The tags were there already: none is created again.
        assert_eq!(tags_created(&world).await, before, "{which}");
        let again = export(&mut ada, mine).await;
        assert_eq!(String::from_utf8(again.bytes).unwrap(), text, "{which}");

        // Written by hand: CRLF or LF between names, blank lines and
        // spaces around them dropped, a repeat in another case kept once.
        // A new tag that two rows name is created once, by the import.
        let file = "slug,tags,target_url\n\
                    c,\" promo \r\n\r\nFresh\n\",https://e.com/c\n\
                    d,fresh,https://e.com/d\n\
                    e,,https://e.com/e\n";
        let answer = import(&mut ada, mine, file).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{which}");
        assert_eq!(tag_names(&world, "c").await, ["Fresh", "Promo"], "{which}");
        assert_eq!(tag_names(&world, "d").await, ["Fresh"], "{which}");
        assert!(tag_names(&world, "e").await.is_empty(), "{which}");
        let created = tags_created(&world).await;
        assert_eq!(created.len(), 5, "{which}: {created:?}");
        let fresh = &world.t.db.list_tags(mine).await.unwrap();
        let fresh = fresh.iter().find(|tag| tag.name == "Fresh").unwrap();
        assert_eq!(created[4], format!("tag:{}", fresh.id), "{which}");
        let (events, _) = world.t.db.list_events(2, 0).await.unwrap();
        assert_eq!(
            (events[1].action.as_str(), events[0].action.as_str()),
            ("link.imported", "tag.created"),
            "{which}"
        );
    }
}

/// Tags in a file follow the rules of tags on one link; a refused file
/// creates no tag either.
#[tokio::test]
async fn tags_in_an_import_are_checked() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let eleven: Vec<String> = (1..=11).map(|n| format!("t{n}")).collect();
    let ten = eleven[..10].join("\n");
    let eleven = eleven.join("\n");
    let long = "x".repeat(33);
    let file = format!(
        "target_url,tags\n\
         https://e.com/1,\"{ten}\"\n\
         https://e.com/2,\"{ten}\nT1\"\n\
         https://e.com/3,\"{eleven}\"\n\
         https://e.com/4,{long}\n\
         https://e.com/5,a\tb\n\
         https://e.com/6,new\n"
    );
    let answer = import(&mut ada, mine, &file).await;
    // Rows count lines: the quoted cells of ten and eleven names above
    // span that many lines each.
    assert_eq!(
        rows(&answer),
        [
            row(23, Some("tags"), "A link has at most 10 tags."),
            row(
                34,
                Some("tags"),
                "Use 1 to 32 characters, without control characters."
            ),
            row(
                35,
                Some("tags"),
                "Use 1 to 32 characters, without control characters."
            ),
        ]
    );
    assert!(slugs(&world, mine).await.is_empty());
    assert!(world.t.db.list_tags(mine).await.unwrap().is_empty());
    assert!(tags_created(&world).await.is_empty());
}

/// The export says each link's status, taken down included; the import
/// ignores the column and refuses blocked destinations as creating one
/// link does (docs/adr/0016-abuse-controls.md).
#[tokio::test]
async fn statuses_and_blocked_hosts() {
    let world = World::new().await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let change = hywarp_db::Change {
        at: START,
        by: Some(ada_user.id),
    };
    // Before anything loads the blocklist.
    world
        .t
        .db
        .create_blocked_host("evil.example", "", &change)
        .await
        .unwrap();
    world
        .t
        .db
        .create_blocked_host("late.example", "", &change)
        .await
        .unwrap();
    for (slug, expires_at, disabled) in [
        ("on", None, false),
        ("old", Some(START + 10), false),
        ("off", None, true),
        ("down", None, false),
    ] {
        let mut body = json!({"slug": slug, "target_url": "https://e.com", "disabled": disabled});
        if let Some(at) = expires_at {
            body["expires_at"] = json!(at);
        }
        let made = create(&mut ada, mine, body).await;
        assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    }
    world
        .t
        .db
        .create_takedown("down", "phishing", &change)
        .await
        .unwrap()
        .unwrap();
    // A link written before its host was blocked: the create check never
    // saw the block, so it goes in directly.
    world
        .t
        .db
        .create_link(&hywarp_db::NewLink {
            workspace_id: mine,
            slug: "late",
            target_url: "https://www.late.example/",
            title: "",
            expires_at: None,
            disabled_at: None,
            mobile_only: false,
            tags: &[],
            change,
        })
        .await
        .unwrap();
    world.clock.advance(10);
    let text = String::from_utf8(export(&mut ada, mine).await.bytes).unwrap();
    let statuses: Vec<&str> = text
        .lines()
        .skip(1)
        .map(|line| line.split(',').nth(5).unwrap())
        .collect();
    assert_eq!(
        statuses,
        ["active", "expired", "disabled", "taken_down", "blocked"]
    );

    // A blocked host or one of its subdomains, as creating one link would.
    let file =
        "target_url,status\nhttps://e.com/fine,taken_down\nhttps://a.evil.example/x,active\n";
    let answer = import(&mut ada, mine, file).await;
    assert_eq!(
        rows(&answer),
        [row(
            3,
            Some("target_url"),
            "This destination is blocked. Choose another."
        )]
    );
    assert_eq!(slugs(&world, mine).await.len(), 5);
    let answer = import(
        &mut ada,
        mine,
        "target_url,status\nhttps://e.com/fine,nonsense\n",
    )
    .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
}

/// Export is every member's, import a creator's; others get `404`.
#[tokio::test]
async fn csv_follows_the_workspace_roles() {
    let world = World::new().await;
    let (mut owner, owner_user) = world.signed_in("owner@example.com", Role::Member).await;
    let (mut viewer, viewer_user) = world.signed_in("viewer@example.com", Role::Member).await;
    let (mut member, member_user) = world.signed_in("member@example.com", Role::Member).await;
    let (mut admin, _) = world.signed_in("admin@example.com", Role::Admin).await;
    let acme = organization(
        &world,
        &[
            (&owner_user, "owner"),
            (&viewer_user, "viewer"),
            (&member_user, "member"),
        ],
    )
    .await;
    link(&mut owner, acme, "acme").await;
    let file = "target_url,slug\nhttps://e.com,from-member\n";

    let answer = export(&mut viewer, acme).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(
        String::from_utf8(answer.bytes)
            .unwrap()
            .contains("\r\nacme,")
    );
    let answer = import(&mut viewer, acme, file).await;
    let json = problem(&answer, StatusCode::FORBIDDEN);
    assert_eq!(json["detail"], "Viewers cannot import links.");
    let answer = import(&mut member, acme, file).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    assert_eq!(slugs(&world, acme).await, ["acme", "from-member"]);

    // A site admin who is not a member, and nobody signed in.
    problem(&export(&mut admin, acme).await, StatusCode::NOT_FOUND);
    problem(&import(&mut admin, acme, file).await, StatusCode::NOT_FOUND);
    problem(&export(&mut admin, 9999).await, StatusCode::NOT_FOUND);
    let mut nobody = world.client();
    problem(&export(&mut nobody, acme).await, StatusCode::UNAUTHORIZED);
    problem(
        &import(&mut nobody, acme, file).await,
        StatusCode::UNAUTHORIZED,
    );

    // The import changes state, so a session needs its CSRF token.
    member.csrf = None;
    let answer = import(&mut member, acme, "target_url\nhttps://e.com\n").await;
    problem(&answer, StatusCode::FORBIDDEN);
}

/// Scripts import with an API token, which needs no CSRF token.
#[tokio::test]
async fn csv_from_an_api_token() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let token = ada
        .call(
            Method::POST,
            "/api/v1/me/tokens",
            Some(json!({"name": "ci"})),
        )
        .await
        .json()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let bearer = format!("Bearer {token}");
    let mut script = world.client();
    let answer = script
        .send(
            Method::POST,
            &path(mine),
            Some(("text/csv", b"target_url,slug\nhttps://e.com,ci\n".to_vec())),
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    let answer = script
        .call_with(
            Method::GET,
            &path(mine),
            None,
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
}

/// Every row is checked by the rules of one link, and one problem stops
/// the whole file.
#[tokio::test]
async fn every_row_is_checked() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let long = "t".repeat(201);
    let file = format!(
        " Target_URL ,SLUG,title,expires_at,disabled,created_at\r\n\
         https://e.com/ok,ok,Fine,,no,whatever\r\n\
         ftp://x,bad slug,,,,\r\n\
         https://e.com,ok,,,,\r\n\
         https://e.com,api,,,,\r\n\
         https://e.com,,{long},,,\r\n\
         https://e.com,,,2023-11-14T22:13:20Z,,\r\n\
         https://e.com,,,tomorrow,,\r\n\
         https://e.com,,,,maybe,\r\n\
         https://e.com,,\r\n\
         http://127.0.0.1:8080/x,,,,,\r\n\
         https://e.com/fine,,,2023-11-14T22:13:21Z,TRUE,\r\n"
    );
    let answer = import(&mut ada, mine, &file).await;
    let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["detail"], "Nothing was imported. Problems found: 10.");
    assert_eq!(
        rows(&answer),
        [
            row(
                3,
                Some("slug"),
                "Use 1 to 64 letters, digits, dashes or underscores."
            ),
            row(
                3,
                Some("target_url"),
                "The destination must start with http:// or https://."
            ),
            row(
                4,
                Some("slug"),
                "This slug is already on row 2. Choose another."
            ),
            row(5, Some("slug"), "This slug is reserved. Choose another."),
            row(6, Some("title"), "Use at most 200 characters."),
            row(7, Some("expires_at"), "Choose a time in the future."),
            row(
                8,
                Some("expires_at"),
                "Use a UTC date and time such as 2030-12-31T23:59:59Z."
            ),
            row(9, Some("disabled"), "Use true or false."),
            row(10, None, "This row has 3 fields but the header has 6."),
            row(
                11,
                Some("target_url"),
                "The destination cannot point at this service. Use the address it leads to."
            ),
        ]
    );
    assert!(slugs(&world, mine).await.is_empty());

    // What is wrong with the header, and nothing about the rows it would
    // misread.
    let answer = import(&mut ada, mine, "slug,url,Slug\nx,y,z\n").await;
    assert_eq!(
        rows(&answer),
        [
            row(
                1,
                None,
                "Column 2 is not one of slug, target_url, title, expires_at, disabled, status, created_at, tags, mobile_only. Rename or remove it."
            ),
            row(1, Some("slug"), "This column appears twice. Keep one."),
            row(1, Some("target_url"), "This column is required."),
        ]
    );

    // At most 100 problems are listed; all are counted.
    let file = format!("target_url\n{}", "x\n".repeat(150));
    let answer = import(&mut ada, mine, &file).await;
    let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["detail"], "Nothing was imported. Problems found: 150.");
    let listed = rows(&answer);
    assert_eq!(listed.len(), 100);
    assert_eq!(listed[99].0, 101);

    // Files that are not CSV this reads.
    for (bytes, detail, listed) in [
        (
            vec![b't', 0xff, 0xfe],
            "The file must be UTF-8 text.",
            vec![],
        ),
        (
            b"target_url\n\"open".to_vec(),
            "The file is not valid CSV.",
            vec![row(2, None, "A quoted field is not closed.")],
        ),
        (
            Vec::new(),
            "The file is empty. Its first row names the columns, such as slug,target_url,title.",
            vec![],
        ),
        (
            "\u{feff}target_url\r\n\r\n".as_bytes().to_vec(),
            "The file has no links.",
            vec![],
        ),
        (
            format!("target_url\n{}", "https://e.com\n".repeat(5001)).into_bytes(),
            "A file may hold at most 5000 links.",
            vec![],
        ),
    ] {
        let answer = import_bytes(&mut ada, mine, bytes).await;
        let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json["detail"], detail);
        assert_eq!(rows(&answer), listed, "{detail}");
    }
    // 5000 links are within the file's limit, though not within the hour's.
    let file = format!("target_url\n{}", "https://e.com\n".repeat(5000));
    let answer = import(&mut ada, mine, &file).await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);
}

/// The import takes up to 1 MiB, more than the API's other routes.
#[tokio::test]
async fn imports_are_at_most_a_mebibyte() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let header = b"target_url\n".to_vec();
    let mut file = header.clone();
    file.resize(1024 * 1024, b'x');
    let answer = import_bytes(&mut ada, mine, file.clone()).await;
    assert_eq!(
        rows(&answer),
        [row(
            2,
            Some("target_url"),
            "The destination must start with http:// or https://."
        )]
    );
    file.push(b'x');
    let answer = import_bytes(&mut ada, mine, file).await;
    problem(&answer, StatusCode::PAYLOAD_TOO_LARGE);
    // The JSON routes keep their own, smaller limit.
    let big = json!({"target_url": format!("https://e.com/{}", "x".repeat(70 * 1024))});
    let answer = create(&mut ada, mine, big).await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
}

/// An import creates its links with their history and one audit event,
/// or nothing when any slug is taken.
#[tokio::test]
async fn an_import_creates_every_link_or_none() {
    let world = World::new().await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut bob, _) = world.signed_in("bob@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let bobs = personal(&mut bob).await;
    link(&mut bob, bobs, "bobs").await;
    let gone = link(&mut ada, mine, "gone").await;
    ada.call(Method::DELETE, &format!("/api/v1/links/{gone}"), None)
        .await;

    // Taken anywhere stops the file; a deleted link's slug is free.
    let answer = import(
        &mut ada,
        mine,
        "slug,target_url\ngone,https://e.com/g\nbobs,https://e.com/b\n,https://e.com/n\n",
    )
    .await;
    let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["detail"], "Nothing was imported. Problems found: 1.");
    assert_eq!(
        rows(&answer),
        [row(3, Some("slug"), "This slug is taken. Choose another.")]
    );
    assert!(slugs(&world, mine).await.is_empty());

    let answer = import(
        &mut ada,
        mine,
        "slug,target_url,title,expires_at,disabled\n\
         gone,https://e.com/g, Back ,2030-01-01,yes\n\
         ,https://e.com/n,,,\n",
    )
    .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    assert_eq!(answer.json(), json!({"created": 2}));
    let made = world.t.db.workspace_links(mine).await.unwrap();
    assert_eq!(made.len(), 2);
    assert_eq!(
        (
            made[0].slug.as_str(),
            made[0].title.as_str(),
            made[0].expires_at,
            made[0].disabled_at,
            made[0].created_by
        ),
        (
            "gone",
            "Back",
            Some(1_893_456_000),
            Some(START),
            Some(ada_user.id)
        )
    );
    assert_eq!(made[1].slug.len(), hywarp_links::GENERATED_LEN);
    assert_eq!((made[1].expires_at, made[1].disabled_at), (None, None));
    for link in &made {
        let history = world.t.db.link_history(link.id).await.unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].change_type, "created");
    }
    let (events, _) = world.t.db.list_events(1, 0).await.unwrap();
    assert_eq!(events[0].action, "link.imported");
    assert_eq!(
        events[0].target.as_deref(),
        Some(format!("workspace:{mine}:links:2").as_str())
    );
    assert_eq!(events[0].created_by, Some(ada_user.id));
}

/// An import counts every row against the hourly creation limit.
#[tokio::test]
async fn imports_count_against_the_creation_limit() {
    let world = World::with_env(&[("LINK_CREATE_PER_HOUR", "3")]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    link(&mut ada, mine, "one").await;
    let three = "target_url\nhttps://e.com/1\nhttps://e.com/2\nhttps://e.com/3\n";
    let refused = import(&mut ada, mine, three).await;
    problem(&refused, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.header(header::RETRY_AFTER), "3600");
    assert_eq!(slugs(&world, mine).await, ["one"]);
    world.clock.advance(10);
    let two = "target_url\nhttps://e.com/1\nhttps://e.com/2\n";
    let answer = import(&mut ada, mine, two).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    // The budget is spent, by the import's rows too.
    let refused = import(&mut ada, mine, "target_url\nhttps://e.com/x\n").await;
    assert_eq!(refused.header(header::RETRY_AFTER), "3590");
    let refused = create(&mut ada, mine, json!({"target_url": "https://e.com"})).await;
    problem(&refused, StatusCode::TOO_MANY_REQUESTS);
}

/// Generated slugs never repeat within a file, and one taken by a link
/// in the database is replaced.
#[tokio::test]
async fn generated_slugs_in_an_import() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let one = "target_url\nhttps://e.com\n";
    let two = "target_url\nhttps://e.com/1\nhttps://e.com/2\n";

    // Every byte zero: the second row of a file finds no slug of its own.
    world.clock.fix_randomness();
    problem(
        &import(&mut ada, mine, two).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
    let answer = import(&mut ada, mine, one).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    assert_eq!(slugs(&world, mine).await, ["2222222"]);
    // Taken in the database, and nothing else to try.
    problem(
        &import(&mut ada, mine, one).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );

    // A different slug each time: the taken one is replaced.
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    link(&mut ada, mine, "2222222").await;
    world.clock.count_randomness();
    let answer = import(&mut ada, mine, two).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    assert_eq!(slugs(&world, mine).await, ["2222222", "4444444", "3333333"]);

    world.clock.break_randomness();
    problem(
        &import(&mut ada, mine, one).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
    // Slugs of one's own need none.
    let answer = import(&mut ada, mine, "slug,target_url\nown,https://e.com\n").await;
    assert_eq!(answer.status, StatusCode::CREATED);
}

/// Faults in the middle of an export or import.
#[tokio::test]
async fn faults() {
    const DROP_MEMBERS: &str = "DROP TABLE workspace_members";
    const POISON_LINKS: &str = "UPDATE links SET created_at = 'poison'";
    const DROP_LINK_TAGS: &str = "DROP TABLE link_tags";
    const FAIL_INSERTS: &str =
        "CREATE TRIGGER f BEFORE INSERT ON links BEGIN SELECT RAISE(ABORT, 'fault'); END";
    // Someone takes the slug while the import writes, every time.
    const RACE: &str = "CREATE TRIGGER f BEFORE INSERT ON links WHEN NEW.title <> 'race' BEGIN \
         INSERT INTO links (workspace_id, slug, target_url, title, created_at, updated_at) \
         VALUES (NEW.workspace_id, NEW.slug, NEW.target_url, 'race', 1, 1); END";
    let file = "slug,target_url\nnew,https://e.com\n";
    for (fault, import_too, status) in [
        (DROP_MEMBERS, true, StatusCode::INTERNAL_SERVER_ERROR),
        (POISON_LINKS, false, StatusCode::INTERNAL_SERVER_ERROR),
        (DROP_LINK_TAGS, false, StatusCode::INTERNAL_SERVER_ERROR),
        (FAIL_INSERTS, true, StatusCode::INTERNAL_SERVER_ERROR),
        (RACE, true, StatusCode::CONFLICT),
    ] {
        let world = World::new().await;
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        link(&mut ada, mine, "live").await;
        world.t.db.execute_raw_for_tests(fault).await;
        if import_too {
            let answer = import(&mut ada, mine, file).await;
            problem(&answer, status);
        } else {
            problem(&export(&mut ada, mine).await, status);
        }
    }
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    world.t.db.execute_raw_for_tests(DROP_MEMBERS).await;
    problem(
        &export(&mut ada, mine).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
    // The blocklist cannot be loaded.
    let world = World::new().await;
    let (mut ada, ada_user) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let change = hywarp_db::Change {
        at: START,
        by: Some(ada_user.id),
    };
    world
        .t
        .db
        .create_blocked_host("evil.example", "", &change)
        .await
        .unwrap();
    world
        .t
        .db
        .execute_raw_for_tests("UPDATE blocked_hosts SET created_at = 'poison'")
        .await;
    problem(
        &import(&mut ada, mine, file).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
    // The export needs the blocklist too, for each link's status.
    problem(
        &export(&mut ada, mine).await,
        StatusCode::INTERNAL_SERVER_ERROR,
    );
}

/// `mobile_only` goes out as its own column and comes back from it; a file
/// without the column, as older exports are, imports as before.
#[tokio::test]
async fn mobile_only_goes_out_and_back_in() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let made = create(
            &mut ada,
            mine,
            json!({"slug": "app", "target_url": "https://e.com/app", "mobile_only": true}),
        )
        .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        link(&mut ada, mine, "all").await;
        let text = String::from_utf8(export(&mut ada, mine).await.bytes).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].ends_with(",created_at,tags,mobile_only"), "{text}");
        assert!(lines[1].starts_with("app,"), "{text}");
        assert!(lines[1].ends_with(",,true"), "{text}");
        assert!(lines[2].starts_with("all,"), "{text}");
        assert!(lines[2].ends_with(",,false"), "{text}");

        let answer = import(
            &mut ada,
            mine,
            "slug,target_url,mobile_only\n\
             m1,https://e.com/1,true\n\
             m2,https://e.com/2,YES\n\
             m3,https://e.com/3,1\n\
             m4,https://e.com/4,\n\
             m5,https://e.com/5,false\n\
             m6,https://e.com/6,no\n\
             m7,https://e.com/7,0\n",
        )
        .await;
        assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
        let answer = import(&mut ada, mine, "slug,target_url\nold,https://e.com/old\n").await;
        assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
        let flags: Vec<(String, bool)> = world
            .t
            .db
            .workspace_links(mine)
            .await
            .unwrap()
            .into_iter()
            .map(|link| (link.slug, link.mobile_only.0))
            .collect();
        let expected = [
            ("app", true),
            ("all", false),
            ("m1", true),
            ("m2", true),
            ("m3", true),
            ("m4", false),
            ("m5", false),
            ("m6", false),
            ("m7", false),
            ("old", false),
        ]
        .map(|(slug, flag)| (slug.to_string(), flag));
        assert_eq!(flags, expected, "{which}");

        // Anything else is refused, on its row and column, with nothing made.
        let answer = import(
            &mut ada,
            mine,
            "slug,target_url,disabled,mobile_only\nx1,https://e.com/x,,phones\nx2,https://e.com/x,off,sure\n",
        )
        .await;
        assert_eq!(
            rows(&answer),
            [
                row(2, Some("mobile_only"), "Use true or false."),
                row(3, Some("disabled"), "Use true or false."),
                row(3, Some("mobile_only"), "Use true or false."),
            ],
            "{which}"
        );
        assert_eq!(slugs(&world, mine).await.len(), 10, "{which}");
    }
}
