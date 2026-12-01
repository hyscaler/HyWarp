// SPDX-License-Identifier: AGPL-3.0-or-later

//! The installation's own pages (docs/adr/0027-public-pages.md): the
//! files of the public folder, what they never reach, what comes before
//! them, and the slugs they take.

use std::path::{Path, PathBuf};

use super::link_defaults::Team;
use super::links::{create, link, personal};
use super::org_tokens::{token, with};
use super::*;
use crate::public::{CSP, CSP_SCRIPTS, FILE_MAX, contained, content_type};

const HTML: &str = "text/html; charset=utf-8";
const RESERVED: &str = "This slug is reserved. Choose another.";

/// The public folder of `world`'s installation.
fn folder(world: &World) -> PathBuf {
    world.t.dir.path().join("public")
}

/// Writes `bytes` to `name` under `root`, making its folders.
fn put(root: &Path, name: &str, bytes: &[u8]) {
    let path = root.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

async fn get(world: &World, path: &str, headers: &[(&str, &str)]) -> Answer {
    world
        .client()
        .call_with(Method::GET, path, None, headers)
        .await
}

fn text(answer: &Answer) -> String {
    String::from_utf8_lossy(&answer.bytes).into_owned()
}

/// Whether `answer` is the embedded frontend's page.
fn is_frontend(answer: &Answer) -> bool {
    answer.status == StatusCode::OK && answer.header(header::ETAG) == hywarp_web::index().etag
}

#[tokio::test]
async fn files_are_served_with_their_type_and_policy() {
    let world = World::new().await;
    let root = folder(&world);
    put(&root, "privacy/index.html", b"<h1>Privacy</h1>");
    put(&root, "privacy/style.css", b"h1{color:red}");
    put(&root, "logo.png", b"\x89PNG\r\n\x1a\n");
    put(&root, "terms.html", b"<p>Terms</p>");
    put(&root, "about/team/index.htm", b"team");
    put(&root, "data.bin", b"\x00\x01");
    put(&root, "notes", b"plain words");
    for (path, kind, body) in [
        ("/privacy", HTML, "<h1>Privacy</h1>"),
        ("/privacy/", HTML, "<h1>Privacy</h1>"),
        ("/privacy/index.html", HTML, "<h1>Privacy</h1>"),
        (
            "/privacy/style.css",
            "text/css; charset=utf-8",
            "h1{color:red}",
        ),
        ("/logo.png", "image/png", "\u{fffd}PNG\r\n\u{1a}\n"),
        ("/terms.html", HTML, "<p>Terms</p>"),
        ("/about/team/index.htm", HTML, "team"),
    ] {
        let answer = get(&world, path, &[]).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}");
        assert_eq!(answer.header(header::CONTENT_TYPE), kind, "{path}");
        assert_eq!(text(&answer), body, "{path}");
        assert_eq!(
            answer.header(header::CONTENT_SECURITY_POLICY),
            CSP,
            "{path}"
        );
        assert_eq!(answer.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");
        assert_eq!(answer.header(header::X_FRAME_OPTIONS), "DENY");
        assert_eq!(answer.header(header::CACHE_CONTROL), "public, max-age=300");
        assert!(answer.header(header::ETAG).starts_with('"'), "{path}");
        assert!(answer.headers.get(header::CONTENT_DISPOSITION).is_none());
    }
    // A folder without its own index answers nothing for its bare name.
    let team = get(&world, "/about/team", &[]).await;
    assert_eq!(team.status, StatusCode::NOT_FOUND);
    // Any other kind of file is a download.
    for (path, body) in [("/data.bin", "\u{0}\u{1}"), ("/notes", "plain words")] {
        let answer = get(&world, path, &[]).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}");
        assert_eq!(
            answer.header(header::CONTENT_TYPE),
            "application/octet-stream"
        );
        assert_eq!(answer.header(header::CONTENT_DISPOSITION), "attachment");
        assert_eq!(text(&answer), body);
    }
    let head = world.client().call(Method::HEAD, "/privacy", None).await;
    assert_eq!(head.status, StatusCode::OK);
    assert_eq!(head.header(header::CONTENT_TYPE), HTML);
    // Only reading: any other method is not the folder's.
    let post = world.client().call(Method::POST, "/privacy", None).await;
    assert!(!text(&post).contains("<h1>Privacy</h1>"));
}

#[test]
fn every_extension_has_its_type() {
    for (name, kind) in [
        ("a.html", "text/html; charset=utf-8"),
        ("a.htm", "text/html; charset=utf-8"),
        ("A.HTML", "text/html; charset=utf-8"),
        ("a.css", "text/css; charset=utf-8"),
        ("a.js", "text/javascript; charset=utf-8"),
        ("a.png", "image/png"),
        ("a.jpg", "image/jpeg"),
        ("a.JPEG", "image/jpeg"),
        ("a.gif", "image/gif"),
        ("a.webp", "image/webp"),
        ("a.svg", "image/svg+xml"),
        ("a.ico", "image/x-icon"),
        ("a.txt", "text/plain; charset=utf-8"),
        ("a.pdf", "application/pdf"),
        ("a.woff2", "font/woff2"),
        ("a.json", "application/json"),
        ("a.xml", "application/xml"),
        ("a.b.min.css", "text/css; charset=utf-8"),
    ] {
        assert_eq!(content_type(name), Some(kind), "{name}");
    }
    for name in [
        "a",
        "a.exe",
        "a.sh",
        "a.php",
        "a.html.bak",
        "a.svgz",
        "html",
    ] {
        assert_eq!(content_type(name), None, "{name}");
    }
}

#[tokio::test]
async fn scripts_run_only_when_allowed() {
    let world = World::with_env(&[("PUBLIC_SCRIPTS", "true")]).await;
    put(
        &folder(&world),
        "app/index.html",
        b"<script>alert(1)</script>",
    );
    put(&folder(&world), "app/app.js", b"console.log(1)");
    for path in ["/app", "/app/app.js"] {
        let answer = get(&world, path, &[]).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(
            answer.header(header::CONTENT_SECURITY_POLICY),
            CSP_SCRIPTS,
            "{path}"
        );
    }
    // Files of this origin only: an inline script never runs.
    let scripts = |policy: &'static str| {
        policy
            .split("; ")
            .find(|rule| rule.starts_with("script-src"))
    };
    assert_eq!(scripts(CSP_SCRIPTS), Some("script-src 'self'"));
    assert_eq!(scripts(CSP), Some("script-src 'none'"));
    for policy in [CSP, CSP_SCRIPTS] {
        for rule in [
            "object-src 'none'",
            "base-uri 'none'",
            "form-action 'none'",
            "frame-ancestors 'none'",
            "default-src 'self'",
        ] {
            assert!(policy.contains(rule), "{policy}: {rule}");
        }
    }
}

/// A secret beside the folder, and paths that try to reach it or what the
/// folder keeps back.
#[tokio::test]
async fn nothing_outside_or_hidden_is_served() {
    let world = World::new().await;
    let home = world.t.dir.path().to_path_buf();
    let root = folder(&world);
    put(&home, "secret.txt", b"SECRET beside");
    put(&root, ".env", b"SECRET dotfile");
    put(&root, "privacy/.hidden", b"SECRET hidden");
    put(&root, "privacy/index.html", b"policy");
    put(&root, "terms.html", b"terms");
    std::fs::create_dir_all(root.join("empty")).unwrap();
    std::fs::create_dir_all(root.join("odd/index.html")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(home.join("secret.txt"), root.join("outside")).unwrap();
        symlink(&home, root.join("linked")).unwrap();
        symlink(&home, root.join("privacy/up")).unwrap();
        symlink(root.join("terms.html"), root.join("privacy/same.html")).unwrap();
        symlink(home.join("secret.txt"), root.join("privacy/secret.txt")).unwrap();
    }
    for path in [
        "/.env",
        "/privacy/.hidden",
        "/outside",
        "/linked/secret.txt",
        "/privacy/up/secret.txt",
        "/privacy/secret.txt",
        "/privacy/same.html",
        "/privacy/../secret.txt",
        "/privacy/../../secret.txt",
        "/privacy/..%2fsecret.txt",
        "/privacy/..%2Fsecret.txt",
        "/privacy/%2e%2e/secret.txt",
        "/privacy/%2E%2E%2Fsecret.txt",
        "/privacy/.%2e/secret.txt",
        "/privacy/..%5csecret.txt",
        "/privacy/..%255csecret.txt",
        "/privacy/%c0%ae%c0%ae/secret.txt",
        "/privacy/%e2%80%a5/secret.txt",
        "/privacy/index.html%00",
        "/privacy/index.html%00.png",
        "/privacy/C:%5csecret.txt",
        "/privacy/c:/secret.txt",
        "/privacy//secret.txt",
        "/privacy/./index.html",
        "/privacy/index.html::$DATA",
        "/privacy/PRIVAC~1",
        "/privacy/con",
        "/privacy/nul.html",
        "/privacy/index.html.",
        "/empty",
        "/empty/",
        "/odd",
        "/odd/",
        "/terms.html/",
        "/privacy/missing.html",
        "/privacy/index.html/x",
        "/privacy/a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/q",
    ] {
        let answer = get(&world, path, &[]).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
        assert!(!text(&answer).contains("SECRET"), "{path}");
        assert!(!text(&answer).contains("policy"), "{path}");
    }
    // Inside the folder's own paths, every miss is the same plain answer.
    let missing = get(&world, "/privacy/../secret.txt", &[]).await;
    assert_eq!(text(&missing), "Not found");
    assert_eq!(missing.header(header::CACHE_CONTROL), "no-store");
}

/// The resolved file must lie in the folder by whole components; this is
/// what refuses a link or junction that the step by step check missed.
#[test]
fn containment_compares_whole_components() {
    let base = tempfile::tempdir().unwrap();
    let root = base.path().join("public");
    assert!(contained(&root, &root.join("privacy").join("index.html")));
    assert!(contained(&root, &root));
    assert!(!contained(&root, &base.path().join("public2").join("a")));
    assert!(!contained(&root, &base.path().join("secret.txt")));
    assert!(!contained(&root, base.path()));
    assert!(!contained(&root, &base.path().join("other").join("public")));
}

#[cfg(unix)]
#[tokio::test]
async fn an_unreadable_file_is_not_found() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new().await;
    let locked = folder(&world).join("locked.html");
    put(&folder(&world), "locked.html", b"locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&locked).is_ok() {
        // Running as root, which reads it anyway.
        return;
    }
    let answer = get(&world, "/locked.html", &[]).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn files_are_capped() {
    capture_logs();
    let world = World::new().await;
    assert_eq!(FILE_MAX, 8 << 20, "8 MiB, as docs/DEPLOYMENT.md says");
    let size = usize::try_from(FILE_MAX).unwrap();
    put(&folder(&world), "largest.pdf", &vec![b'a'; size]);
    put(&folder(&world), "too-large.pdf", &vec![b'a'; size + 1]);
    let largest = get(&world, "/largest.pdf", &[]).await;
    assert_eq!(largest.status, StatusCode::OK);
    assert_eq!(largest.bytes.len(), size);
    assert_eq!(largest.header(header::CONTENT_TYPE), "application/pdf");
    let refused = get(&world, "/too-large.pdf", &[]).await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND);
    let lines = logged();
    let warned = lines
        .iter()
        .find(|line| line.contains("too large to serve"))
        .unwrap();
    assert!(warned.contains("path=\"/too-large.pdf\""), "{warned}");
    assert!(warned.contains(&format!("len={}", size + 1)), "{warned}");
}

#[tokio::test]
async fn unchanged_files_answer_not_modified() {
    let world = World::new().await;
    put(&folder(&world), "terms.html", b"terms");
    let first = get(&world, "/terms.html", &[]).await;
    let tag = first.header(header::ETAG).to_string();
    for sent in [tag.clone(), format!("\"other\", {tag}")] {
        let again = get(&world, "/terms.html", &[("if-none-match", &sent)]).await;
        assert_eq!(again.status, StatusCode::NOT_MODIFIED, "{sent}");
        assert_eq!(again.header(header::ETAG), tag);
        assert_eq!(again.header(header::CACHE_CONTROL), "public, max-age=300");
        assert!(again.bytes.is_empty());
    }
    let other = get(&world, "/terms.html", &[("if-none-match", "\"other\"")]).await;
    assert_eq!(other.status, StatusCode::OK);
    // A changed file has a new tag.
    put(&folder(&world), "terms.html", b"new terms");
    let changed = get(&world, "/terms.html", &[("if-none-match", &tag)]).await;
    assert_eq!(changed.status, StatusCode::OK);
    assert_ne!(changed.header(header::ETAG), tag);
    assert_eq!(text(&changed), "new terms");
}

/// The application's own paths come before the folder, and an entry they
/// hide is logged.
#[tokio::test]
async fn the_application_comes_first() {
    capture_logs();
    let world = World::new().await;
    let root = folder(&world);
    for name in [
        "dashboard/index.html",
        "Sign-In/index.html",
        "index.html",
        "assets/app.js",
        "api/v1/site",
        "healthz",
        "metrics",
    ] {
        put(&root, name, b"from the folder");
    }
    put(&root, "about/index.html", b"about us");
    for path in ["/", "/dashboard", "/dashboard/", "/Sign-In", "/index.html"] {
        let answer = get(&world, path, &[]).await;
        assert!(is_frontend(&answer), "{path}");
    }
    let health = get(&world, "/healthz", &[]).await;
    assert_eq!(health.json()["status"], "ok");
    let site = get(&world, "/api/v1/site", &[]).await;
    assert_eq!(site.json()["privacy_url"], json!(null));
    for path in ["/assets/app.js", "/metrics"] {
        let answer = get(&world, path, &[]).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
        assert!(!text(&answer).contains("from the folder"), "{path}");
    }
    // A reserved name the application leaves to pages is the folder's.
    assert_eq!(text(&get(&world, "/about", &[]).await), "about us");
    let lines = logged();
    for name in [
        "dashboard",
        "Sign-In",
        "index.html",
        "assets",
        "api",
        "healthz",
        "metrics",
    ] {
        assert!(
            lines
                .iter()
                .any(|line| line.contains("path of the application")
                    && line.contains(&format!("name=\"{name}\""))),
            "{name}: {lines:?}"
        );
    }
    assert!(!lines.iter().any(|line| line.contains("name=\"about\"")));
}

/// A slug an entry has is refused like a reserved one, on every way a
/// slug is chosen; a generated slug skips it.
#[tokio::test]
async fn slugs_of_entries_are_refused() {
    let world = World::new().await;
    let root = folder(&world);
    put(&root, "about-us/index.html", b"about");
    put(&root, "launch.html", b"launch");
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    for slug in ["about-us", "About-Us", " ABOUT-US "] {
        let refused = create(
            &mut ada,
            mine,
            json!({"slug": slug, "target_url": "https://e.com"}),
        )
        .await;
        let json = problem(&refused, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json["errors"]["slug"], RESERVED, "{slug}");
    }
    link(&mut ada, mine, "about-us-2").await;
    let id = link(&mut ada, mine, "keep").await;
    let path = format!("/api/v1/links/{id}");
    for slug in ["about-us", "ABOUT-us"] {
        let refused = ada
            .call(Method::PATCH, &path, Some(json!({"slug": slug})))
            .await;
        let json = problem(&refused, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json["errors"]["slug"], RESERVED, "{slug}");
    }
    let csv = ada
        .send(
            Method::POST,
            &format!("/api/v1/workspaces/{mine}/links.csv"),
            Some((
                "text/csv",
                b"target_url,slug\nhttps://e.com/a,fine\nhttps://e.com/b,About-us\n".to_vec(),
            )),
            &[],
        )
        .await;
    let json = problem(&csv, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json["rows"],
        json!([{"row": 3, "column": "slug", "message": RESERVED}])
    );

    // An organization token is refused the same.
    let mut team = Team::new(&world).await;
    let org = team.org;
    let (_, secret) = token(&mut team.admin, org, "admin").await;
    let refused = with(
        &world,
        &secret,
        Method::POST,
        &format!("/api/v1/workspaces/{org}/links"),
        Some(json!({"slug": "about-us", "target_url": "https://e.com"})),
    )
    .await;
    let json = problem(&refused, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["errors"]["slug"], RESERVED);
}

#[tokio::test]
async fn generated_slugs_skip_entries() {
    let world = World::new().await;
    // Random bytes of zeros make `2222222`, of ones `3333333`.
    put(&folder(&world), "2222222/index.html", b"page");
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let new = json!({"target_url": "https://e.com"});
    world.clock.count_randomness();
    let made = create(&mut ada, mine, new.clone()).await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    assert_eq!(made.json()["slug"], "3333333");
    world.clock.fix_randomness();
    let failed = create(&mut ada, mine, new).await;
    assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR);
}

/// Imports one link without a slug into `workspace`.
async fn import_one(client: &mut Client, workspace: i64) -> Answer {
    let path = format!("/api/v1/workspaces/{workspace}/links.csv");
    let body = b"target_url\nhttps://e.com/a\n".to_vec();
    client
        .send(Method::POST, &path, Some(("text/csv", body)), &[])
        .await
}

#[tokio::test]
async fn generated_slugs_of_an_import_skip_entries() {
    let world = World::new().await;
    put(&folder(&world), "2222222/index.html", b"page");
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    world.clock.count_randomness();
    let imported = import_one(&mut ada, mine).await;
    assert_eq!(
        imported.status,
        StatusCode::CREATED,
        "{:?}",
        imported.json()
    );
    let links = world.t.db.workspace_links(mine).await.unwrap();
    assert_eq!(links.first().unwrap().slug, "3333333");
    world.clock.fix_randomness();
    let failed = import_one(&mut ada, mine).await;
    assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR);
}

/// An entry that appears after a link with its name hides the link, which
/// is logged once, when the folder is read and found changed. The folder
/// is read again every few seconds.
#[tokio::test]
async fn a_later_entry_hides_a_link_and_says_so() {
    capture_logs();
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let id = link(&mut ada, mine, "launch").await;
    put(&folder(&world), "launch/index.html", b"the launch page");
    let hides = |lines: &[String]| {
        lines
            .iter()
            .filter(|line| line.contains("hides") && line.contains("name=\"launch\""))
            .count()
    };
    // The entries read when the link was made are still in use.
    let first = get(&world, "/launch", &[]).await;
    assert_eq!(first.status, StatusCode::FOUND);
    world.clock.advance(4);
    assert_eq!(get(&world, "/launch", &[]).await.status, StatusCode::FOUND);
    assert_eq!(hides(&logged()), 0);
    capture_logs();
    world.clock.advance(1);
    let page = get(&world, "/launch", &[]).await;
    assert_eq!(text(&page), "the launch page");
    assert_eq!(hides(&logged()), 1);
    // Read again and unchanged: nothing more is logged.
    capture_logs();
    world.clock.advance(5);
    assert_eq!(text(&get(&world, "/launch", &[]).await), "the launch page");
    let lines = logged();
    assert_eq!(hides(&lines), 0);
    assert!(!lines.iter().any(|line| line.contains("public folder read")));
    // The hidden link can still be changed under its own slug.
    let kept = ada
        .call(
            Method::PATCH,
            &format!("/api/v1/links/{id}"),
            Some(json!({"slug": "launch", "title": "Kept"})),
        )
        .await;
    assert_eq!(kept.status, StatusCode::OK, "{:?}", kept.json());
    // Removing the entry brings the link back.
    std::fs::remove_dir_all(folder(&world).join("launch")).unwrap();
    world.clock.advance(5);
    assert_eq!(get(&world, "/launch", &[]).await.status, StatusCode::FOUND);
}

/// The server reads the folder when it starts, so a hidden link shows in
/// the log before anyone asks.
#[tokio::test]
async fn the_folder_is_read_at_start() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    link(&mut ada, mine, "launch").await;
    put(&folder(&world), "launch/index.html", b"page");
    world.clock.advance(5);
    capture_logs();
    world.app.read_public_folder().await;
    let lines = logged();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("hides") && line.contains("name=\"launch\"")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("entries=1")),
        "{lines:?}"
    );
    // In setup mode there is nothing to read.
    let dir = tempfile::tempdir().unwrap();
    let (_, runtime) = TestClock::new();
    let setup = App::setup(
        dir.path().to_path_buf(),
        HashMap::new(),
        "s".into(),
        runtime,
    );
    capture_logs();
    setup.read_public_folder().await;
    assert!(logged().is_empty());
}

#[tokio::test]
async fn the_short_host_serves_no_files() {
    let world = World::with_env(&[("SHORT_URL", "https://s.example")]).await;
    put(&folder(&world), "about-us/index.html", b"ABOUT PAGE");
    put(&folder(&world), "privacy/index.html", b"POLICY PAGE");
    let short = [("host", "s.example")];
    for path in ["/about-us", "/privacy", "/privacy/", "/about-us/index.html"] {
        let answer = get(&world, path, &short).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{path}");
        assert!(!text(&answer).contains("PAGE"), "{path}");
    }
    // A slug path there is a short link or nothing.
    let unknown = get(&world, "/about-us", &short).await;
    assert!(text(&unknown).contains("There is no link here"));
    let dashboard = [("host", "127.0.0.1:8080")];
    assert_eq!(
        text(&get(&world, "/about-us", &dashboard).await),
        "ABOUT PAGE"
    );
}

#[tokio::test]
async fn without_a_folder_nothing_changes() {
    // No folder, an empty setting, and a setting that names a file.
    capture_logs();
    let off = World::with_env(&[("PUBLIC_DIR", "")]).await;
    put(&folder(&off), "privacy/index.html", b"policy");
    let file = World::with_env(&[("PUBLIC_DIR", "public.txt")]).await;
    put(file.t.dir.path(), "public.txt", b"not a folder");
    let missing = World::new().await;
    for world in [&off, &file, &missing] {
        let answer = get(world, "/privacy", &[]).await;
        assert!(is_frontend(&answer));
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        link(&mut ada, mine, "public").await;
    }
    let lines = logged();
    assert!(
        !lines.iter().any(|line| line.contains("public folder")),
        "{lines:?}"
    );
    // In setup mode the folder is not read either.
    let dir = tempfile::tempdir().unwrap();
    put(&dir.path().join("public"), "privacy/index.html", b"policy");
    let (_, runtime) = TestClock::new();
    let setup = App::setup(
        dir.path().to_path_buf(),
        HashMap::new(),
        "s".into(),
        runtime,
    );
    let answer = Client::new(router(setup.clone()))
        .call(Method::GET, "/privacy", None)
        .await;
    assert!(is_frontend(&answer));
    let site = Client::new(router(setup))
        .call(Method::GET, "/api/v1/site", None)
        .await;
    assert_eq!(
        site.json(),
        json!({"public_url": null, "short_url": null, "privacy_url": null})
    );
    assert_eq!(site.header(header::CACHE_CONTROL), "no-store");
}

#[tokio::test]
async fn the_site_names_its_privacy_policy() {
    let world = World::with_env(&[("PRIVACY_URL", "/privacy")]).await;
    let site = get(&world, "/api/v1/site", &[]).await;
    assert_eq!(site.status, StatusCode::OK);
    assert_eq!(
        site.json(),
        json!({
            "public_url": "http://127.0.0.1:8080",
            "short_url": "http://127.0.0.1:8080",
            "privacy_url": "/privacy"
        })
    );
    assert_eq!(site.header(header::CACHE_CONTROL), "public, max-age=300");
}

/// The site names the short-link origin apart from its own when
/// `SHORT_URL` is set (the short host itself answers `404`, ADR 0014), and the rest of the API stays
/// `no-store`.
#[tokio::test]
async fn the_site_names_its_short_link_address() {
    let world = World::with_env(&[
        ("PUBLIC_URL", "https://links.test"),
        ("SHORT_URL", "https://s.test"),
    ])
    .await;
    let site = get(&world, "/api/v1/site", &[("host", "links.test")]).await;
    assert_eq!(
        site.json(),
        json!({
            "public_url": "https://links.test",
            "short_url": "https://s.test",
            "privacy_url": null
        })
    );
    let short = get(&world, "/api/v1/site", &[("host", "s.test")]).await;
    assert_eq!(short.status, StatusCode::NOT_FOUND);
    let other = get(&world, "/api/v1/auth/sso", &[]).await;
    assert_eq!(other.header(header::CACHE_CONTROL), "no-store");
}

/// The brief page of detailed analytics links to the privacy policy, a
/// path made absolute on `PUBLIC_URL`, since the page may be on the short
/// host.
#[tokio::test]
async fn the_brief_page_links_to_the_privacy_policy() {
    let browser = [
        (
            "user-agent",
            "Mozilla/5.0 (X11; Linux x86_64; rv:120.0) Gecko/20100101 Firefox/120.0",
        ),
        ("accept", "text/html,application/xhtml+xml,*/*;q=0.8"),
    ];
    for (privacy, href) in [
        (Some("/privacy"), Some("http://127.0.0.1:8080/privacy")),
        (
            Some("https://example.com/p?a=1&b=2"),
            Some("https://example.com/p?a=1&amp;b=2"),
        ),
        (None, None),
    ] {
        let mut env = vec![
            ("ANALYTICS_DETAILED", "true"),
            ("ANALYTICS_SCREEN", "everywhere"),
        ];
        env.extend(privacy.map(|url| ("PRIVACY_URL", url)));
        let world = World::with_env(&env).await;
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        link(&mut ada, mine, "Launch").await;
        let page = text(&get(&world, "/Launch", &browser).await);
        assert!(page.contains("Continue to this address"), "{page}");
        match href {
            Some(href) => assert!(
                page.contains(&format!(
                    "<p class=\"note\"><a href=\"{href}\" rel=\"noreferrer\">Privacy</a></p>"
                )),
                "{page}"
            ),
            None => assert!(!page.contains("Privacy"), "{page}"),
        }
    }
}
