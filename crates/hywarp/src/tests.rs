// SPDX-License-Identifier: AGPL-3.0-or-later

//! Every command run in process. The server itself and the background
//! service are run as real processes in `tests/binary.rs`.

use std::io::Cursor;

use hywarp_db::testkit::{self, TestDb};
use hywarp_db::{NewSession, NewUser, Role};

use super::*;

const PASSWORD: &str = "correct horse battery";

/// What a command printed and returned.
struct Ran {
    code: u8,
    out: String,
    err: String,
}

/// A writer that refuses everything.
struct Broken;

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("gone"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("gone"))
    }
}

/// A reader that fails.
struct Unreadable;

impl io::Read for Unreadable {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("unreadable"))
    }
}

impl BufRead for Unreadable {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        Err(io::Error::other("unreadable"))
    }

    fn consume(&mut self, _: usize) {}
}

/// Answers given line by line, then the end of the input. The commands are
/// run with this rather than [`Lines`], which has its own test: an input
/// that never ends would keep a wizard asking forever, and a test hanging.
struct Script(std::vec::IntoIter<String>);

impl Script {
    fn new(input: &str) -> Script {
        Script(
            input
                .lines()
                .map(String::from)
                .collect::<Vec<_>>()
                .into_iter(),
        )
    }
}

impl Input for Script {
    fn line(&mut self) -> io::Result<String> {
        self.0
            .next()
            .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))
    }

    fn secret(&mut self) -> io::Result<String> {
        self.line()
    }
}

/// How long a command may run before its test fails. None takes more than
/// a few seconds; one that never ends (a server that should have refused
/// to start, a wizard that asks forever) must not hang the tests.
const PATIENCE: Duration = Duration::from_secs(60);

/// Keeps what a command prints, and panics once that is more than any
/// command prints: a wizard asking the same question without end.
struct Capped(Vec<u8>);

impl Write for Capped {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        assert!(self.0.len() < 1 << 20, "the command prints without end");
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Runs `args` in `home` with `env`, `input` as standard input.
fn hywarp(home: &Path, env: &[(&str, &str)], input: &str, args: &[&str]) -> Ran {
    hywarp_as(home, env, None, input, args)
}

fn hywarp_as(
    home: &Path,
    env: &[(&str, &str)],
    euid: Option<u32>,
    input: &str,
    args: &[&str],
) -> Ran {
    hywarp_full(home, env, euid, input, args, &home.join("no-such-program"))
}

/// The built `hywarp` binary, in the first folder above this test binary
/// that has it: `target/debug/`, whether cargo keeps this test binary in
/// `deps/` or deeper in `build/`. Cargo builds it before running any tests
/// because tests/binary.rs needs it.
fn real_binary() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let name = format!("hywarp{}", std::env::consts::EXE_SUFFIX);
    let found = exe
        .ancestors()
        .skip(1)
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file());
    found.unwrap_or_else(|| panic!("hywarp is not built above {}", exe.display()))
}

fn hywarp_full(
    home: &Path,
    env: &[(&str, &str)],
    euid: Option<u32>,
    input: &str,
    args: &[&str],
    server: &Path,
) -> Ran {
    let args: Vec<OsString> = std::iter::once("hywarp")
        .chain(args.iter().copied())
        .map(OsString::from)
        .collect();
    let env: HashMap<String, String> = env
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let (home, server) = (home.to_path_buf(), server.to_path_buf());
    let mut lines = Script::new(input);
    // On its own thread, so the test can stop waiting for it.
    let (done, ran) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut out, mut err) = (Capped(Vec::new()), Vec::new());
        let code = run(Context {
            args,
            env,
            home,
            euid,
            server: (server, vec!["start".into()]),
            input: &mut lines,
            out: &mut out,
            err: &mut err,
        });
        let _ = done.send(Ran {
            code,
            out: String::from_utf8(out.0).unwrap(),
            err: String::from_utf8(err).unwrap(),
        });
    });
    ran.recv_timeout(PATIENCE).expect("the command ends")
}

#[cfg(unix)]
fn is_root() -> bool {
    hywarp_service::effective_uid() == Some(0)
}

#[cfg(unix)]
fn chmod(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A folder whose `.env` points at a fresh, migrated SQLite database.
async fn installed() -> TestDb {
    let t = testkit::sqlite().await;
    hywarp_config::write_env(
        t.dir.path(),
        &[("DATABASE_URL", t.database.url().expose().to_string())],
    )
    .unwrap();
    t
}

async fn with_user(t: &TestDb, email: &str) -> hywarp_db::User {
    let hash = hywarp_auth::hash_password(PASSWORD).unwrap();
    t.db.create_user(&NewUser {
        email,
        name: "Ada",
        role: Role::Admin,
        password_hash: &hash,
        change: hywarp_db::Change { at: 1, by: None },
        email_verified: true,
    })
    .await
    .unwrap()
}

/// A `.env` that `load` refuses, and the reason it gives: on Unix that
/// others can read it, on Windows (no file modes) a bad database URL.
fn refused_env(home: &Path) -> &'static str {
    let env = home.join(".env");
    if cfg!(unix) {
        std::fs::write(&env, "DATABASE_URL=sqlite://x.db\n").unwrap();
        #[cfg(unix)]
        chmod(&env, 0o644);
        "only its owner may read it"
    } else {
        std::fs::write(&env, "DATABASE_URL=nope\n").unwrap();
        "must start with"
    }
}

#[test]
fn version_help_and_usage() {
    let dir = tempfile::tempdir().unwrap();
    let ran = hywarp(dir.path(), &[], "", &["version"]);
    assert_eq!(
        (ran.code, ran.out.as_str()),
        (0, concat!("hywarp ", env!("CARGO_PKG_VERSION"), "\n"))
    );
    let ran = hywarp(dir.path(), &[], "", &["--help"]);
    assert_eq!(ran.code, 0);
    assert!(ran.out.contains("Usage: hywarp"), "{}", ran.out);
    let ran = hywarp(dir.path(), &[], "", &["no-such-command"]);
    assert_eq!(ran.code, 2);
    assert!(ran.err.contains("unrecognized subcommand"), "{}", ran.err);
}

#[test]
fn output_that_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut err = Vec::new();
    let code = run(Context {
        args: vec!["hywarp".into(), "version".into()],
        env: HashMap::new(),
        home: dir.path().into(),
        euid: None,
        server: (PathBuf::new(), Vec::new()),
        input: &mut Lines(Box::new(Cursor::new(Vec::new()))),
        out: &mut Broken,
        err: &mut err,
    });
    assert_eq!(code, 1);
    assert_eq!(
        String::from_utf8(err).unwrap(),
        "error: Cannot write the output: gone.\n"
    );
}

#[test]
fn the_home_folder() {
    let exe = Path::new("/opt/hywarp/hywarp");
    assert_eq!(home(&HashMap::new(), exe), Path::new("/opt/hywarp"));
    let env = HashMap::from([(HOME_ENV.to_string(), "/srv/app".to_string())]);
    assert_eq!(home(&env, exe), Path::new("/srv/app"));
    assert_eq!(home(&HashMap::new(), Path::new("/")), PathBuf::new());
}

#[test]
fn verbatim_drive_paths_are_made_plain() {
    let plain = |path: &str| plain_path(PathBuf::from(path));
    assert_eq!(
        plain(r"\\?\C:\hywarp\hywarp.exe"),
        Path::new(r"C:\hywarp\hywarp.exe")
    );
    for kept in [
        r"\\?\UNC\server\share\hywarp.exe",
        "/opt/hywarp/hywarp",
        r"\\?\",
    ] {
        assert_eq!(plain(kept), Path::new(kept));
    }
}

#[test]
fn lines() {
    let mut lines = Lines(Box::new(Cursor::new(b"one\r\ntwo\nthree".to_vec())));
    assert_eq!(lines.line().unwrap(), "one");
    assert_eq!(lines.secret().unwrap(), "two");
    assert_eq!(lines.line().unwrap(), "three");
    assert_eq!(
        lines.line().unwrap_err().kind(),
        io::ErrorKind::UnexpectedEof
    );
    assert_eq!(
        Lines(Box::new(Unreadable)).line().unwrap_err().to_string(),
        "unreadable"
    );
    assert_eq!(format!("{lines:?}"), "Lines");
}

#[test]
fn config_check() {
    let dir = tempfile::tempdir().unwrap();
    let ran = hywarp(dir.path(), &[], "", &["config", "check"]);
    assert_eq!(ran.code, 0);
    assert!(ran.out.starts_with("No configuration in "), "{}", ran.out);
    let db = "sqlite://app.db";
    let ran = hywarp(
        dir.path(),
        &[("DATABASE_URL", db)],
        "",
        &["config", "check"],
    );
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.out.contains("Listen: 127.0.0.1:8080\n"), "{}", ran.out);
    assert!(ran.out.contains("Logs: json, level info\n"), "{}", ran.out);
    let hours = hywarp_config::DEFAULT_SESSION_TTL_HOURS;
    assert!(
        ran.out.contains(&format!("Sessions last {hours} hours")),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains("CAPTCHA: off\nAnalytics: daily counters only\nPublic pages: "),
        "{}",
        ran.out
    );
    let env = [
        ("DATABASE_URL", db),
        ("LOG_FORMAT", "text"),
        ("BEHIND_PROXY", "true"),
        ("CAPTCHA_PROVIDER", "hcaptcha"),
        ("CAPTCHA_SITE_KEY", "10000000-ffff-ffff-ffff-000000000001"),
        ("CAPTCHA_SECRET_KEY", "s3cr3t-9"),
    ];
    let other = tempfile::tempdir().unwrap();
    let dir_arg = other.path().display().to_string();
    let ran = hywarp(
        dir.path(),
        &env,
        "",
        &["config", "check", "--dir", &dir_arg],
    );
    assert!(ran.out.contains("Logs: text"), "{}", ran.out);
    assert!(ran.out.contains("8080 behind a proxy\n"), "{}", ran.out);
    assert!(
        ran.out.contains(
            "CAPTCHA: hcaptcha, site key 10000000-ffff-ffff-ffff-000000000001, secret key ***\n"
        ),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains("s3cr3t-9"), "{}", ran.out);
    // Half a CAPTCHA configuration does not start.
    let ran = hywarp(
        dir.path(),
        &[("DATABASE_URL", db), ("CAPTCHA_PROVIDER", "turnstile")],
        "",
        &["config", "check"],
    );
    assert_eq!(
        (ran.code, ran.err.as_str()),
        (
            1,
            "error: CAPTCHA_PROVIDER goes with CAPTCHA_SITE_KEY and CAPTCHA_SECRET_KEY, all three or none.\n"
        )
    );
    let ran = hywarp(
        dir.path(),
        &[("DATABASE_URL", db), ("PORT", "0")],
        "",
        &["config", "check"],
    );
    assert_eq!(
        (ran.code, ran.err.as_str()),
        (1, "error: PORT must be between 1 and 65535.\n")
    );
}

/// `config check` says where the installation's own pages come from and
/// where its privacy policy is (ADR 0027).
#[test]
fn config_check_of_public_pages() {
    let dir = tempfile::tempdir().unwrap();
    let db = ("DATABASE_URL", "sqlite://app.db");
    let check = |env: &[(&str, &str)]| hywarp(dir.path(), env, "", &["config", "check"]);
    let public = dir.path().join("public");
    let ran = check(&[db]);
    let expected = format!(
        "Public pages: {} (not there, so nothing is served)\nPrivacy policy: not set\n",
        public.display()
    );
    assert!(ran.out.contains(&expected), "{}", ran.out);
    std::fs::create_dir(&public).unwrap();
    let ran = check(&[db, ("PRIVACY_URL", "/privacy")]);
    let expected = format!(
        "Public pages: {}, no scripts\nPrivacy policy: /privacy\n",
        public.display()
    );
    assert!(ran.out.contains(&expected), "{}", ran.out);
    let ran = check(&[db, ("PUBLIC_SCRIPTS", "true")]);
    let expected = format!(
        "Public pages: {}, scripts of this origin run\n",
        public.display()
    );
    assert!(ran.out.contains(&expected), "{}", ran.out);
    let ran = check(&[db, ("PUBLIC_DIR", "")]);
    assert!(ran.out.contains("Public pages: off\n"), "{}", ran.out);
    let ran = check(&[db, ("PRIVACY_URL", "http://example.com/privacy")]);
    assert_eq!(
        (ran.code, ran.err.as_str()),
        (
            1,
            "error: PRIVACY_URL must be a path on this server such as /privacy, or an https:// address.\n"
        )
    );
}

/// `config check` ends with the settings a privacy policy describes, in
/// one block (ADR 0022, ADR 0028).
#[test]
fn config_check_of_privacy_settings() {
    let dir = tempfile::tempdir().unwrap();
    let db = ("DATABASE_URL", "sqlite://app.db");
    let on = ("ANALYTICS_DETAILED", "true");
    let check = |env: &[(&str, &str)]| {
        let ran = hywarp(dir.path(), env, "", &["config", "check"]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        ran.out
    };
    let retention = "  Click rows: deleted after 90 days\n\
                     \x20 Addresses and user agents of click rows: blanked after 30 days\n\
                     \x20 Audit events: deleted after 365 days\n\
                     \x20 Addresses of audit events: cleared after 90 days\n";
    let out = check(&[db]);
    let off = format!("Privacy:\n  Detailed analytics: off, daily counters only\n{retention}");
    assert!(out.ends_with(&off), "{out}");
    let out = check(&[db, on]);
    let defaults = format!(
        "Privacy:\n  Detailed analytics: on, a row per click\n\
         \x20 Screen size: outside-europe: read only from visitors the GeoIP database places \
         outside the EEA, the United Kingdom and Switzerland; an unknown place counts as Europe\n\
         \x20 Privacy signals: honoured: a click with Sec-GPC: 1 or DNT: 1 is counted and keeps \
         no row\n{retention}"
    );
    assert!(out.ends_with(&defaults), "{out}");
    let out = check(&[
        db,
        on,
        ("ANALYTICS_SCREEN", "everywhere"),
        ("ANALYTICS_HONOUR_GPC", "false"),
        ("ANALYTICS_RETENTION_DAYS", "14"),
        ("AUDIT_RETENTION_DAYS", "30"),
        ("AUDIT_IP_RETENTION_DAYS", "7"),
    ]);
    let set = "  Screen size: everywhere: read from every browser, which needs a consent basis \
               of your own\n\
               \x20 Privacy signals: ignored\n\
               \x20 Click rows: deleted after 14 days\n\
               \x20 Addresses and user agents of click rows: blanked after 14 days\n\
               \x20 Audit events: deleted after 30 days\n\
               \x20 Addresses of audit events: cleared after 7 days\n";
    assert!(out.ends_with(set), "{out}");
    let out = check(&[db, on, ("ANALYTICS_SCREEN", "never")]);
    assert!(
        out.contains("  Screen size: never: read from no visitor\n"),
        "{out}"
    );
    let out = check(&[db, ("ANALYTICS_IDENTIFIER_DAYS", "1")]);
    assert!(
        out.contains("  Addresses and user agents of click rows: blanked after 1 day\n"),
        "{out}"
    );
}

/// `config check` says what is kept of each click, and opens the GeoIP
/// database as the server would.
#[test]
fn config_check_of_detailed_analytics() {
    let dir = tempfile::tempdir().unwrap();
    let db = ("DATABASE_URL", "sqlite://app.db");
    let on = ("ANALYTICS_DETAILED", "true");
    let check = |env: &[(&str, &str)]| hywarp(dir.path(), env, "", &["config", "check"]);
    let ran = check(&[
        db,
        on,
        ("ANALYTICS_RETENTION_DAYS", "30"),
        ("GEOIP_DOWNLOAD", "false"),
    ]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.contains(
            "Analytics: a row per click with address and user agent (shown to nobody), \
             kept 30 days, no location\n"
        ),
        "{}",
        ran.out
    );
    // By default the server downloads DB-IP's database; checking the
    // configuration fetches nothing.
    let ran = check(&[db, on]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let expected = format!(
        "kept 90 days, location from DB-IP's free database, downloaded to {} and \
         refreshed monthly\n",
        dir.path().join("data/geoip").display()
    );
    assert!(ran.out.contains(&expected), "{}", ran.out);
    assert!(!dir.path().join("data/geoip").exists());
    // With a MaxMind account it is GeoLite2 City, and the key is not shown.
    let ran = check(&[
        db,
        on,
        ("MAXMIND_ACCOUNT_ID", "123456"),
        ("MAXMIND_LICENSE_KEY", "s3cret_mmk"),
    ]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let expected = format!(
        "location from MaxMind's GeoLite2 City, downloaded to {} with account 123456 and \
         license key ***, refreshed when MaxMind publishes\n",
        dir.path().join("data/geoip").display()
    );
    assert!(ran.out.contains(&expected), "{}", ran.out);
    assert!(!ran.out.contains("s3cret") && !ran.err.contains("s3cret"));
    hywarp_http::testkit::write_city_database(dir.path());
    let ran = check(&[db, on, ("GEOIP_DATABASE", "city.mmdb")]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.contains(
            "Analytics: a row per click with address and user agent (shown to nobody), \
             kept 90 days, location from a Test-City database\n"
        ),
        "{}",
        ran.out
    );
    // A database that is not there, and one named without the setting.
    let ran = check(&[db, on, ("GEOIP_DATABASE", "none.mmdb")]);
    let missing = dir.path().join("none.mmdb");
    let expected = format!(
        "error: GEOIP_DATABASE: {} cannot be read as an MMDB database: ",
        missing.display()
    );
    assert_eq!(ran.code, 1);
    assert!(ran.err.starts_with(&expected), "{}", ran.err);
    assert_eq!(ran.out, "");
    let ran = check(&[db, ("GEOIP_DATABASE", "city.mmdb")]);
    assert_eq!(
        (ran.code, ran.err.as_str()),
        (1, "error: GEOIP_DATABASE needs ANALYTICS_DETAILED=true.\n")
    );
}

#[test]
fn root_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        &["start"][..],
        &[],
        &["setup"],
        &["migrate"],
        &["admin", "reset-password", "a@b.co"],
        &["admin", "erase-visitor", "--address", "203.0.113.5"],
        &["service", "start"],
        &["service", "restart"],
    ] {
        let ran = hywarp_as(dir.path(), &[], Some(0), "", args);
        assert_eq!(ran.code, 1, "{args:?}");
        assert_eq!(
            ran.err,
            "error: Refusing to run as root. Run hywarp as an unprivileged user.\n"
        );
    }
    // Other users are fine.
    assert_eq!(
        hywarp_as(dir.path(), &[], Some(1000), "", &["migrate"]).err,
        format!("error: {NOT_SET_UP}\n")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn migrate() {
    let t = installed().await;
    let home = t.dir.path().to_path_buf();
    let ran = tokio::task::spawn_blocking(move || hywarp(&home, &[], "", &["migrate"]))
        .await
        .unwrap();
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.starts_with("Database sqlite://") && ran.out.ends_with(" is up to date.\n"),
        "{}",
        ran.out
    );
    // The migration record is gone, so the first migration runs again and
    // finds its tables.
    t.db.execute_raw_for_tests("DELETE FROM _sqlx_migrations")
        .await;
    let home = t.dir.path().to_path_buf();
    let ran = tokio::task::spawn_blocking(move || hywarp(&home, &[], "", &["migrate"]))
        .await
        .unwrap();
    assert!(
        ran.err.starts_with("error: Cannot migrate the database: "),
        "{}",
        ran.err
    );
}

#[test]
fn migrate_failures() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("file"), "").unwrap();
    let ran = hywarp(
        dir.path(),
        &[("DATABASE_URL", "sqlite://file/x.db")],
        "",
        &["migrate"],
    );
    assert!(
        ran.err
            .starts_with("error: Cannot connect to the database: "),
        "{}",
        ran.err
    );
    let refused = refused_env(dir.path());
    let ran = hywarp(dir.path(), &[], "", &["migrate"]);
    assert!(ran.err.contains(refused), "{}", ran.err);
}

/// The database step's answers for a SQLite file; empty takes the default.
fn sqlite_step(path: &str) -> String {
    format!("sqlite\n{path}\n")
}

/// Answers for every question of `hywarp setup`, given the database step
/// and the answer to "Install now?".
fn setup_answers(database: &str, install: &str) -> String {
    format!("\n18080\n\nyes\n{database}Ada\nada@example.com\n{PASSWORD}\n{PASSWORD}\n{install}\n")
}

#[test]
fn terminal_setup() {
    let dir = tempfile::tempdir().unwrap();
    let input = [
        // Server: wrong, then right.
        "nope\nx\n\nmaybe\n",
        "::1\n8443\n\n\n",
        // Database: an unknown kind, unreachable servers, then SQLite.
        "oracle\n\n",
        "postgres\npostgres://u@127.0.0.1:1/db\n",
        // A SQLite file inside a file cannot be created.
        &sqlite_step("file/x.db"),
        &sqlite_step(""),
        // Admin: passwords that differ, a bad email, then right.
        &format!("Ada\nada@example.com\n{PASSWORD}\nsomething else\n"),
        &format!("Ada\nnope\n{PASSWORD}\n{PASSWORD}\n"),
        &format!("Ada\nada@example.com\n{PASSWORD}\n{PASSWORD}\n"),
        "y\n",
    ]
    .concat();
    std::fs::write(dir.path().join("file"), "").unwrap();
    let ran = hywarp(dir.path(), &[], &input, &["setup"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    for expected in [
        "Public URL [http://127.0.0.1:8080]: ",
        "  bind_host: Enter an IP address, such as 0.0.0.0 or 127.0.0.1.\n  port: Use a port between 1 and 65535.\n",
        "Public URL [http://[::1]:8443]: ",
        "  kind: Choose one of: ",
        "  url: Could not connect: ",
        "  path: Could not connect: ",
        "  password: The two passwords differ.\n",
        "  email: Enter a valid email address.\n",
        "Listen: ::1:8443\n",
        "Admin: ada@example.com\n",
        "Setup complete.",
    ] {
        assert!(ran.out.contains(expected), "{expected:?} in {}", ran.out);
    }
    let config = hywarp_config::load(dir.path(), &HashMap::new())
        .unwrap()
        .unwrap();
    assert_eq!(config.server.public_url.as_str(), "http://[::1]:8443");
    assert!(dir.path().join(DEFAULT_SQLITE).exists());
    // Once is enough.
    let ran = hywarp(dir.path(), &[], "", &["setup"]);
    assert!(ran.err.contains("is already set up"), "{}", ran.err);
}

#[test]
fn terminal_setup_cut_short_at_every_question() {
    let full = [
        "nope\nx\n\nmaybe\n",
        "::1\n8443\n\n\n",
        // Fails without connecting, which would be slow.
        "oracle\nx\n",
        &sqlite_step(""),
        &format!("Ada\nada@example.com\n{PASSWORD}\nsomething else\n"),
        &format!("Ada\nada@example.com\n{PASSWORD}\n{PASSWORD}\n"),
    ]
    .concat();
    let lines: Vec<&str> = full.split_inclusive('\n').collect();
    // All of them still leaves "Install now?" unanswered.
    for n in 0..=lines.len() {
        let dir = tempfile::tempdir().unwrap();
        let ran = hywarp(dir.path(), &[], &lines[..n].concat(), &["setup"]);
        assert_eq!(
            ran.err, "error: Cannot read the answer: unexpected end of file.\n",
            "after {n} lines"
        );
    }
}

#[test]
fn crypto_errors() {
    assert_eq!(
        crypto_error(hywarp_auth::CryptoError::Randomness),
        format!(
            "Cannot make a secret: {}.",
            hywarp_auth::CryptoError::Randomness
        )
    );
}

#[test]
fn terminal_setup_behind_a_proxy() {
    let dir = tempfile::tempdir().unwrap();
    let ran = hywarp(
        dir.path(),
        &[],
        &setup_answers(&sqlite_step(""), ""),
        &["setup"],
    );
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.contains("Listen: 127.0.0.1:18080 behind a proxy\n"),
        "{}",
        ran.out
    );
}

#[test]
fn terminal_setup_stops() {
    let dir = tempfile::tempdir().unwrap();
    // Declined at the review.
    let ran = hywarp(
        dir.path(),
        &[],
        &setup_answers(&sqlite_step(""), "no"),
        &["setup"],
    );
    assert_eq!(
        ran.err, "error: Setup cancelled. Nothing was written.\n",
        "{}",
        ran.out
    );
    assert!(!dir.path().join(".env").exists());
    // Input ends at a line, then at a password.
    let ran = hywarp(dir.path(), &[], "\n", &["setup"]);
    assert_eq!(
        ran.err,
        "error: Cannot read the answer: unexpected end of file.\n"
    );
    let input = format!("\n\n\n\n{}Ada\na@b.co\n", sqlite_step(""));
    let ran = hywarp(dir.path(), &[], &input, &["setup"]);
    assert_eq!(
        ran.err,
        "error: Cannot read the answer: unexpected end of file.\n"
    );
    let ran = hywarp(dir.path(), &[], "\n\n\n\nx\n", &["setup"]);
    assert_eq!(
        ran.err,
        "error: Cannot read the answer: unexpected end of file.\n"
    );
    // A terminal that cannot be written to.
    let mut err = Vec::new();
    let code = run(Context {
        args: vec!["hywarp".into(), "setup".into()],
        env: HashMap::new(),
        home: dir.path().into(),
        euid: None,
        server: (PathBuf::new(), Vec::new()),
        input: &mut Lines(Box::new(Cursor::new(Vec::new()))),
        out: &mut Broken,
        err: &mut err,
    });
    assert_eq!(code, 1);
    assert_eq!(
        String::from_utf8(err).unwrap(),
        "error: Cannot write to the terminal: gone.\n"
    );
    // A configuration that cannot be read.
    let refused = refused_env(dir.path());
    let ran = hywarp(dir.path(), &[], "", &["setup"]);
    assert!(ran.err.contains(refused), "{}", ran.err);
}

#[tokio::test(flavor = "multi_thread")]
async fn terminal_setup_joins_a_database_set_up_already() {
    let t = testkit::sqlite().await;
    with_user(&t, "eve@example.com").await;
    let home = tempfile::tempdir().unwrap();
    let path = t.dir.path().join("test.db").display().to_string();
    let input = setup_answers(&sqlite_step(&path), "");
    let dir = home.path().to_path_buf();
    let ran = tokio::task::spawn_blocking(move || hywarp(&dir, &[], &input, &["setup"]))
        .await
        .unwrap();
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.contains(
            "\nThis database was set up already, so no admin was created: sign in with its \
             admin account.\nSetup complete."
        ),
        "{}",
        ran.out
    );
    assert!(home.path().join(".env").exists());
    assert_eq!(t.db.count_users().await.unwrap(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn terminal_setup_into_a_used_database() {
    let t = testkit::sqlite().await;
    // A member with the admin's email, and no admin yet.
    t.db.create_user(&NewUser {
        email: "ada@example.com",
        name: "Ada",
        role: Role::Member,
        password_hash: "hash",
        change: hywarp_db::Change { at: 1, by: None },
        email_verified: true,
    })
    .await
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let path = t.dir.path().join("test.db").display().to_string();
    let input = setup_answers(&sqlite_step(&path), "");
    let dir = home.path().to_path_buf();
    let ran = tokio::task::spawn_blocking(move || hywarp(&dir, &[], &input, &["setup"]))
        .await
        .unwrap();
    assert_eq!(
        ran.err,
        "error: Setup failed. That email already has an account in this database.\n"
    );
    assert!(!home.path().join(".env").exists());
}

/// Runs `admin reset-password` in a blocking thread.
async fn reset(t: &TestDb, input: &str, args: &[&str]) -> Ran {
    let (home, input) = (t.dir.path().to_path_buf(), input.to_string());
    let args: Vec<String> = ["admin", "reset-password"]
        .iter()
        .chain(args)
        .map(|s| s.to_string())
        .collect();
    tokio::task::spawn_blocking(move || {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        hywarp(&home, &[], &input, &args)
    })
    .await
    .unwrap()
}

const NEW: &str = "another long password\nanother long password\n";

/// A runtime whose clock jumps to the next timer, so two seconds of
/// waiting take none.
fn paused() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap()
}

/// [`bind`], and how long it took on the runtime's clock. A bind that
/// never gives up fails the test.
async fn bound(address: SocketAddr) -> (std::io::Result<tokio::net::TcpListener>, Duration) {
    let asked = tokio::time::Instant::now();
    let bound = tokio::time::timeout(Duration::from_secs(60), bind(address)).await;
    (bound.expect("bind gives up"), asked.elapsed())
}

#[test]
fn a_busy_address_is_waited_for() {
    paused().block_on(async {
        // Freed after a moment, as by a server that is stopping.
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = taken.local_addr().unwrap();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(250)).await;
            drop(taken);
        });
        let (listener, waited) = bound(address).await;
        assert_eq!(listener.unwrap().local_addr().unwrap(), address);
        assert_eq!(waited, Duration::from_millis(300));
    });
}

#[test]
fn a_taken_address_is_given_up_after_two_seconds() {
    paused().block_on(async {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (listener, waited) = bound(taken.local_addr().unwrap()).await;
        assert_eq!(listener.unwrap_err().kind(), std::io::ErrorKind::AddrInUse);
        assert_eq!(waited, Duration::from_secs(2));
    });
}

#[test]
fn an_address_that_can_never_be_bound_fails_at_once() {
    paused().block_on(async {
        // Reserved for documentation (RFC 5737): no machine has it.
        let (listener, waited) = bound("192.0.2.1:8080".parse().unwrap()).await;
        assert_ne!(listener.unwrap_err().kind(), std::io::ErrorKind::AddrInUse);
        assert_eq!(waited, Duration::ZERO);
    });
}

#[tokio::test]
async fn a_running_server_sweeps_expired_sessions() {
    let t = installed().await;
    let ada = with_user(&t, "ada@example.com").await;
    t.db.create_session(&NewSession {
        token_hash: "hash",
        user_id: ada.id,
        csrf_token: "csrf",
        mfa_pending: false,
        now: 1,
        expires_at: 2,
        ip: "127.0.0.1",
        user_agent: "test",
    })
    .await
    .unwrap();
    let config = hywarp_config::load(t.dir.path(), &HashMap::new()).unwrap();
    let ready = Ready {
        db: t.db.clone(),
        config: Arc::new(config.unwrap()),
        geo: Arc::new(hywarp_http::GeoIp::none()),
    };
    let sweeping = tokio::spawn(sweep(App::ready(ready, Runtime::system())));
    let swept = async {
        while t.db.session("hash", 0).await.unwrap().is_some() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let swept = tokio::time::timeout(Duration::from_secs(10), swept).await;
    sweeping.abort();
    assert!(swept.is_ok(), "the expired session is still there");
}

/// A click row of detailed analytics made at `at`, on link 1.
async fn add_visit(t: &TestDb, at: i64) {
    let visit = hywarp_db::NewVisit {
        link_id: 1,
        at,
        ip: "203.0.113.5",
        user_agent: "test",
        device: "desktop",
        os: "Linux",
        browser: "Firefox",
        referrer_host: "",
        bot: false,
        country: "",
        city: "",
        lat_tenths: None,
        lon_tenths: None,
        screen_token: None,
        visitor: "",
    };
    assert!(t.db.record_visit(&visit).await.unwrap());
}

/// A click row on link 1 from `ip`.
async fn add_visit_from(t: &TestDb, ip: &str) {
    let visit = hywarp_db::NewVisit {
        link_id: 1,
        at: 1_700_000_000,
        ip,
        user_agent: "Mozilla/5.0 (X11; Linux x86_64) Firefox/120.0",
        device: "desktop",
        os: "Linux",
        browser: "Firefox",
        referrer_host: "",
        bot: false,
        country: "",
        city: "",
        lat_tenths: None,
        lon_tenths: None,
        screen_token: None,
        visitor: "",
    };
    assert!(t.db.record_visit(&visit).await.unwrap());
}

/// Runs `admin erase-visitor` with `args` in a blocking thread.
async fn erase_visitor(t: &TestDb, args: &[&str]) -> Ran {
    let home = t.dir.path().to_path_buf();
    let args: Vec<String> = ["admin", "erase-visitor"]
        .iter()
        .chain(args)
        .map(|s| s.to_string())
        .collect();
    tokio::task::spawn_blocking(move || {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        hywarp(&home, &[], "", &args)
    })
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn one_visitor_is_erased_on_request() {
    let t = installed().await;
    for ip in [
        "203.0.113.5",
        "::ffff:203.0.113.5",
        "198.51.100.7",
        "2001:db8::1",
        "203.0.113.50",
    ] {
        add_visit_from(&t, ip).await;
    }
    let erased = |count: usize| {
        format!(
            "Click rows erased: {count}. The daily click counts stay as they are. \
             Clicks older than 30 days keep no address, so none of them can be found by one.\n"
        )
    };
    // An IPv4 address goes in both the forms a socket writes it.
    let ran = erase_visitor(&t, &["--address", " 203.0.113.5 "]).await;
    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    assert_eq!(ran.out, erased(2));
    assert_eq!(visits(&t).await, 3);
    // An IPv6 address in another spelling, and an IPv4 one written mapped.
    let ran = erase_visitor(&t, &["--address", "2001:DB8:0::1"]).await;
    assert_eq!(ran.out, erased(1));
    let ran = erase_visitor(&t, &["--address", "::ffff:198.51.100.7"]).await;
    assert_eq!(ran.out, erased(1));
    let ran = erase_visitor(&t, &["--address", "192.0.2.1"]).await;
    assert_eq!(ran.out, erased(0));
    assert_eq!(visits(&t).await, 1);
    // The audit log says what was done and how much, never to whom.
    let (events, _) = t.db.list_events(10, 0).await.unwrap();
    let logged: Vec<(&str, Option<&str>, Option<&str>)> = events
        .iter()
        .map(|e| (e.action.as_str(), e.target.as_deref(), e.ip.as_deref()))
        .collect();
    assert_eq!(
        logged,
        [
            ("visitor.erased", Some("click rows: 0"), None),
            ("visitor.erased", Some("click rows: 1"), None),
            ("visitor.erased", Some("click rows: 1"), None),
            ("visitor.erased", Some("click rows: 2"), None),
        ]
    );
    // What is not an address is refused before the database is opened.
    for wrong in ["203.0.113", "203.0.113.5/32", "example.com", ""] {
        let ran = erase_visitor(&t, &["--address", wrong]).await;
        assert_eq!(
            (ran.code, ran.err.as_str()),
            (
                1,
                "error: That is not an IP address. Write it like 203.0.113.5 or 2001:db8::1.\n"
            ),
            "{wrong}"
        );
    }
    assert_eq!(visits(&t).await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn erasing_a_visitor_that_fails() {
    let t = installed().await;
    add_visit_from(&t, "203.0.113.5").await;
    // An audit event that cannot be written does not undo the erasure.
    t.db.execute_raw_for_tests(
        "CREATE TRIGGER f BEFORE INSERT ON audit_events BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    let ran = erase_visitor(&t, &["--address", "203.0.113.5"]).await;
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(visits(&t).await, 0);
    add_visit_from(&t, "203.0.113.5").await;
    t.db.execute_raw_for_tests(
        "CREATE TRIGGER g BEFORE DELETE ON link_visits BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    let ran = erase_visitor(&t, &["--address", "203.0.113.5"]).await;
    assert_eq!(ran.code, 1);
    assert!(
        ran.err.starts_with("error: Cannot erase the click rows: "),
        "{}",
        ran.err
    );
    assert_eq!(visits(&t).await, 1);
    // Without an installation there is nothing to erase.
    let empty = tempfile::tempdir().unwrap();
    let ran = hywarp(
        empty.path(),
        &[],
        "",
        &["admin", "erase-visitor", "--address", "203.0.113.5"],
    );
    assert_eq!(ran.err, format!("error: {NOT_SET_UP}\n"));
    // A database that cannot be opened.
    let blocker = empty.path().join("a-file");
    std::fs::write(&blocker, b"").unwrap();
    let url = format!("sqlite://{}/hywarp.db", blocker.display());
    let ran = hywarp(
        empty.path(),
        &[("DATABASE_URL", &url)],
        "",
        &["admin", "erase-visitor", "--address", "203.0.113.5"],
    );
    assert_eq!(ran.code, 1);
    assert!(
        ran.err
            .starts_with("error: Cannot connect to the database: "),
        "{}",
        ran.err
    );
}

/// How many click rows there are.
async fn visits(t: &TestDb) -> usize {
    let all = hywarp_db::VisitRange {
        link_id: 1,
        from_day: i64::MIN,
        to_day: i64::MAX,
    };
    t.db.visits(all, i64::MAX, 100).await.unwrap().len()
}

/// Waits, on the real clock, until `expected` click rows are left.
async fn visits_left(t: &TestDb, expected: usize) -> bool {
    let left = async {
        while visits(t).await != expected {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), left)
        .await
        .is_ok()
}

/// The sweep deletes click rows past their retention when the server
/// starts and then every hour. The hour passes on a paused clock.
#[tokio::test]
async fn a_running_server_sweeps_old_click_rows_every_hour() {
    let t = installed().await;
    let now = (Runtime::system().clock)();
    let day = 86_400;
    // The default retention is 90 days: one row is past it, one is not.
    add_visit(&t, now - 91 * day).await;
    add_visit(&t, now - 89 * day).await;
    let config = hywarp_config::load(t.dir.path(), &HashMap::new()).unwrap();
    let ready = Ready {
        db: t.db.clone(),
        config: Arc::new(config.unwrap()),
        geo: Arc::new(hywarp_http::GeoIp::none()),
    };
    let sweeping = tokio::spawn(sweep(App::ready(ready, Runtime::system())));
    assert!(visits_left(&t, 1).await, "the old row is still there");
    // Another old row stays until the next sweep, an hour later.
    add_visit(&t, now - 92 * day).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(visits(&t).await, 2);
    // A minute short of the hour. Once the clock is resumed it runs in real
    // time again, so the margin must outlast a slow runner's query: a
    // second was not enough on Windows.
    tokio::time::pause();
    tokio::time::advance(SWEEP_EVERY - Duration::from_secs(60)).await;
    tokio::time::resume();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(visits(&t).await, 2, "swept before the hour was over");
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(60)).await;
    tokio::time::resume();
    let swept = visits_left(&t, 1).await;
    sweeping.abort();
    assert!(swept, "the hourly sweep did not delete the old row");
}

/// An audit event at `at`, from an address.
async fn add_event(t: &TestDb, at: i64) {
    t.db.record_event(&hywarp_db::NewEvent {
        at,
        actor: None,
        token: None,
        action: "user.signed_in",
        target: None,
        ip: Some("203.0.113.5"),
        workspace_id: None,
        detail: None,
    })
    .await
    .unwrap();
}

/// How many audit events are left, and how many of them keep an address.
async fn events(t: &TestDb) -> (usize, usize) {
    let (events, _) = t.db.list_events(100, 0).await.unwrap();
    let with_ip = events.iter().filter(|event| event.ip.is_some()).count();
    (events.len(), with_ip)
}

/// Waits, on the real clock, until the audit log is `expected`, and the
/// address of the click row is blanked.
async fn swept(t: &TestDb, expected: (usize, usize)) -> bool {
    let done = async {
        loop {
            let blank = t.db.text_for_tests("SELECT ip FROM link_visits").await;
            if events(t).await == expected && blank.as_deref() == Some("") {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), done)
        .await
        .is_ok()
}

/// The sweep also deletes audit events past `AUDIT_RETENTION_DAYS`,
/// clears the address of those past `AUDIT_IP_RETENTION_DAYS`, and
/// blanks the address of click rows past `ANALYTICS_IDENTIFIER_DAYS`, when
/// the server starts and then every hour. The hour passes on a paused
/// clock.
#[tokio::test]
async fn a_running_server_sweeps_old_audit_events_and_addresses_every_hour() {
    let t = installed().await;
    let now = (Runtime::system().clock)();
    let day = 86_400;
    // The defaults: events go after 365 days and their address after 90;
    // a click row's address after 30.
    add_event(&t, now - 366 * day).await;
    add_event(&t, now - 91 * day).await;
    add_event(&t, now - 89 * day).await;
    add_visit(&t, now - 31 * day).await;
    let config = hywarp_config::load(t.dir.path(), &HashMap::new()).unwrap();
    let ready = Ready {
        db: t.db.clone(),
        config: Arc::new(config.unwrap()),
        geo: Arc::new(hywarp_http::GeoIp::none()),
    };
    let sweeping = tokio::spawn(sweep(App::ready(ready, Runtime::system())));
    assert!(swept(&t, (2, 1)).await, "{:?}", events(&t).await);
    // Another old event stays until the next sweep, an hour later.
    add_event(&t, now - 367 * day).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(events(&t).await, (3, 2));
    // A minute short of the hour, with the margin the click row sweep
    // test explains.
    tokio::time::pause();
    tokio::time::advance(SWEEP_EVERY - Duration::from_secs(60)).await;
    tokio::time::resume();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(events(&t).await, (3, 2), "swept before the hour was over");
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(60)).await;
    tokio::time::resume();
    let done = swept(&t, (2, 1)).await;
    sweeping.abort();
    assert!(done, "the hourly sweep did not delete the old event");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_with_a_geoip_database() {
    let t = installed().await;
    let home = t.dir.path().to_path_buf();
    hywarp_http::testkit::write_city_database(&home);
    let env = [
        ("ANALYTICS_DETAILED", "true"),
        ("GEOIP_DATABASE", "city.mmdb"),
    ];
    let dir = home.clone();
    let ran = tokio::task::spawn_blocking(move || {
        serve_once(&dir, &env, "/readyz", r#"{"status":"ready"}"#)
    })
    .await
    .unwrap();
    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "", ""));
    // A database that cannot be read stops the start, with the reason.
    std::fs::write(home.join("city.mmdb"), b"not a database").unwrap();
    let dir = home.clone();
    let ran = tokio::task::spawn_blocking(move || hywarp(&dir, &env, "", &["start"]))
        .await
        .unwrap();
    assert_eq!(ran.code, 1);
    let expected = format!(
        "error: GEOIP_DATABASE: {} cannot be read as an MMDB database: ",
        home.join("city.mmdb").display()
    );
    assert!(ran.err.starts_with(&expected), "{}", ran.err);
}

async fn add_session(t: &TestDb, user_id: i64) {
    t.db.create_session(&NewSession {
        token_hash: "hash",
        user_id,
        csrf_token: "csrf",
        mfa_pending: false,
        now: 1,
        expires_at: i64::MAX,
        ip: "127.0.0.1",
        user_agent: "test",
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn password_reset() {
    let t = installed().await;
    let ada = with_user(&t, "ada@example.com").await;
    let change = hywarp_db::Change { at: 1, by: None };
    t.db.set_totp(ada.id, Some("JBSWY3DPEHPK3PXP"), true, &change)
        .await
        .unwrap();
    add_session(&t, ada.id).await;
    let ran = reset(&t, NEW, &[" ADA@example.com "]).await;
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out
            .ends_with("Password changed for ada@example.com. Sessions ended: 1.\n"),
        "{}",
        ran.out
    );
    let credentials = t.db.credentials(ada.id).await.unwrap().unwrap();
    assert!(hywarp_auth::verify_password(
        &credentials.password_hash,
        "another long password"
    ));
    assert!(credentials.user.totp_enabled);
    let ran = reset(&t, NEW, &["ada@example.com", "--disable-totp"]).await;
    assert!(
        ran.out
            .ends_with("Sessions ended: 0. Two-factor sign-in is off.\n"),
        "{}",
        ran.out
    );
    assert!(
        !t.db
            .credentials(ada.id)
            .await
            .unwrap()
            .unwrap()
            .user
            .totp_enabled
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn password_resets_are_audited() {
    let t = installed().await;
    with_user(&t, "ada@example.com").await;
    let ran = reset(&t, NEW, &["ada@example.com"]).await;
    assert_eq!(ran.code, 0, "{}", ran.err);
    let (events, _) = t.db.list_events(10, 0).await.unwrap();
    assert_eq!(events[0].action, "password.reset");
    assert_eq!(events[0].target.as_deref(), Some("ada@example.com"));
    // A lost event does not undo the reset.
    t.db.execute_raw_for_tests(
        "CREATE TRIGGER f BEFORE INSERT ON audit_events BEGIN SELECT RAISE(ABORT, 'fault'); END",
    )
    .await;
    let ran = reset(&t, NEW, &["ada@example.com"]).await;
    assert_eq!(ran.code, 0, "{}", ran.err);
}

#[tokio::test(flavor = "multi_thread")]
async fn password_reset_refusals() {
    let t = installed().await;
    with_user(&t, "ada@example.com").await;
    let ran = reset(&t, NEW, &["bob@example.com"]).await;
    assert_eq!(
        ran.err,
        "error: No account has the email bob@example.com.\n"
    );
    let ran = reset(
        &t,
        "one long password\nanother password\n",
        &["ada@example.com"],
    )
    .await;
    assert_eq!(
        ran.err,
        "error: The two passwords differ. Nothing was changed.\n"
    );
    let ran = reset(&t, "short\nshort\n", &["ada@example.com"]).await;
    assert_eq!(
        ran.err,
        "error: The new password is not accepted. Use at least 12 characters.\n"
    );
    let ran = reset(&t, "", &["ada@example.com"]).await;
    assert_eq!(
        ran.err,
        "error: Cannot read the answer: unexpected end of file.\n"
    );
    let ran = reset(&t, "another long password\n", &["ada@example.com"]).await;
    assert_eq!(
        ran.err,
        "error: Cannot read the answer: unexpected end of file.\n"
    );
    let ran = tokio::task::spawn_blocking(|| {
        let dir = tempfile::tempdir().unwrap();
        hywarp(dir.path(), &[], NEW, &["admin", "reset-password", "a@b.co"])
    })
    .await
    .unwrap();
    assert_eq!(ran.err, format!("error: {NOT_SET_UP}\n"));
    let ran = tokio::task::spawn_blocking(|| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("file"), "").unwrap();
        let env = [("DATABASE_URL", "sqlite://file/x.db")];
        hywarp(
            dir.path(),
            &env,
            NEW,
            &["admin", "reset-password", "a@b.co"],
        )
    })
    .await
    .unwrap();
    assert!(
        ran.err
            .starts_with("error: Cannot connect to the database: "),
        "{}",
        ran.err
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn password_reset_failures() {
    let faults = [
        (
            "UPDATE users SET totp_last_step = 'poison'",
            "Cannot read the account: ",
        ),
        (
            "CREATE TRIGGER f BEFORE UPDATE OF password_hash ON users BEGIN SELECT RAISE(ABORT, 'fault'); END",
            "Cannot reset the password: ",
        ),
        (
            "CREATE TRIGGER f BEFORE UPDATE OF totp_secret ON users BEGIN SELECT RAISE(ABORT, 'fault'); END",
            "Cannot reset the password: ",
        ),
        (
            "CREATE TRIGGER f BEFORE DELETE ON sessions BEGIN SELECT RAISE(ABORT, 'fault'); END",
            "Cannot reset the password: ",
        ),
    ];
    for (fault, expected) in faults {
        let t = installed().await;
        let ada = with_user(&t, "ada@example.com").await;
        add_session(&t, ada.id).await;
        t.db.execute_raw_for_tests(fault).await;
        let ran = reset(&t, NEW, &["ada@example.com", "--disable-totp"]).await;
        assert!(
            ran.err.starts_with(&format!("error: {expected}")),
            "{fault}: {}",
            ran.err
        );
    }
}

#[test]
fn service_when_nothing_runs() {
    let dir = tempfile::tempdir().unwrap();
    let ran = hywarp(dir.path(), &[], "", &["service", "status"]);
    assert_eq!(
        (ran.code, ran.out.as_str()),
        (EXIT_NOT_RUNNING, "not running\n")
    );
    let ran = hywarp(dir.path(), &[], "", &["service", "log"]);
    assert_eq!((ran.code, ran.out.as_str()), (0, ""));
    let ran = hywarp(dir.path(), &[], "", &["service", "log", "-f"]);
    assert!(ran.err.starts_with("error: Cannot open "), "{}", ran.err);
    let ran = hywarp(dir.path(), &[], "", &["service", "stop"]);
    assert_eq!(ran.out, "not running\n");
    // The program is missing, so starting fails after the stop.
    let ran = hywarp(dir.path(), &[], "", &["service", "restart"]);
    assert!(ran.err.starts_with("error: Cannot run "), "{}", ran.err);
    let ran = hywarp(
        dir.path(),
        &[(SETUP_SECRET_ENV, "given")],
        "",
        &["service", "start"],
    );
    assert!(ran.err.starts_with("error: Cannot run "), "{}", ran.err);
}

#[test]
fn service_start_when_configured() {
    let dir = tempfile::tempdir().unwrap();
    let ran = hywarp(
        dir.path(),
        &[("DATABASE_URL", "sqlite://app.db")],
        "",
        &["service", "start"],
    );
    assert!(ran.err.starts_with("error: Cannot run "), "{}", ran.err);
}

#[test]
fn service_with_a_bad_setup_address_or_configuration() {
    let dir = tempfile::tempdir().unwrap();
    for (env, message) in [
        (
            ("BIND_HOST", "nope"),
            "error: BIND_HOST must be an IP address.\n",
        ),
        (("PORT", "0"), "error: PORT must be between 1 and 65535.\n"),
    ] {
        assert_eq!(
            hywarp(dir.path(), &[env], "", &["service", "start"]).err,
            message
        );
        assert_eq!(hywarp(dir.path(), &[env], "", &["start"]).err, message);
    }
    let refused = refused_env(dir.path());
    for args in [&["service", "start"][..], &["start"]] {
        let ran = hywarp(dir.path(), &[], "", args);
        assert!(ran.err.contains(refused), "{}", ran.err);
    }
}

#[cfg(unix)]
#[test]
fn service_files_that_cannot_be_read() {
    if is_root() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let paths = Paths::new(dir.path());
    hywarp_service::create_private_dir(&paths.logs_dir()).unwrap();
    std::fs::write(paths.log_file(), "line\n").unwrap();
    chmod(&paths.log_file(), 0o000);
    for args in [&["service", "status"][..], &["service", "log"]] {
        let ran = hywarp(dir.path(), &[], "", args);
        assert!(ran.err.starts_with("error: Cannot read "), "{}", ran.err);
    }
    hywarp_service::create_private_dir(&paths.run_dir()).unwrap();
    std::fs::write(paths.lock_file(), "").unwrap();
    chmod(&paths.lock_file(), 0o000);
    for args in [&["service", "status"][..], &["service", "restart"]] {
        let ran = hywarp(dir.path(), &[], "", args);
        assert!(ran.err.starts_with("error: Cannot open "), "{}", ran.err);
    }
}

/// A second server on a SQLite file another server uses, from a folder of
/// its own, stops with a message (docs/adr/0024-several-instances.md).
#[tokio::test(flavor = "multi_thread")]
async fn a_sqlite_database_serves_one_server() {
    let t = installed().await;
    let url = t.database.url().expose().to_string();
    let path = url.strip_prefix("sqlite://").unwrap();
    let held = std::fs::File::create(format!("{path}.lock")).unwrap();
    held.try_lock().unwrap();
    let dir = t.dir.path().to_path_buf();
    let ran = tokio::task::spawn_blocking(move || hywarp(&dir, &[], "", &["start"]))
        .await
        .unwrap();
    assert_eq!(ran.code, 1);
    assert_eq!(
        ran.err,
        format!(
            "error: Cannot lock {path}.lock: another HyWarp server uses this SQLite database. \
             SQLite serves one server; run several on PostgreSQL (docs/DEPLOYMENT.md).\n"
        )
    );
}

/// A server on PostgreSQL takes no lock file: several may share it.
#[tokio::test(flavor = "multi_thread")]
async fn servers_on_postgres_share_the_database() {
    let Some(t) = testkit::postgres().await else {
        return;
    };
    let homes = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    for home in &homes {
        hywarp_config::write_env(
            home.path(),
            &[("DATABASE_URL", t.database.url().expose().to_string())],
        )
        .unwrap();
    }
    // Both at once, each from its own folder.
    let runs: Vec<_> = homes
        .iter()
        .map(|home| {
            let dir = home.path().to_path_buf();
            tokio::task::spawn_blocking(move || {
                serve_once(&dir, &[], "/readyz", r#"{"status":"ready"}"#)
            })
        })
        .collect();
    for run in runs {
        let ran = run.await.unwrap();
        assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    }
}

#[test]
fn start_failures() {
    // The lock is held, here by this test.
    let dir = tempfile::tempdir().unwrap();
    let lock = hywarp_service::hold(&Paths::new(dir.path())).unwrap();
    lock.announce().unwrap();
    let ran = hywarp(dir.path(), &[], "", &["start"]);
    assert!(
        ran.err.starts_with("error: The server is already running"),
        "{}",
        ran.err
    );
    drop(lock);
    // The database cannot be opened; the log level is not a filter.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("file"), "").unwrap();
    let env = [("DATABASE_URL", "sqlite://file/x.db"), ("LOG_LEVEL", "[[[")];
    let ran = hywarp(dir.path(), &env, "", &["start"]);
    assert!(
        ran.err
            .starts_with("error: Cannot connect to the database: "),
        "{}",
        ran.err
    );
    // The port is taken.
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let dir = tempfile::tempdir().unwrap();
    let ran = hywarp(dir.path(), &[("PORT", &port)], "", &["start"]);
    assert!(
        ran.out
            .starts_with("Setup required. Open http://127.0.0.1:"),
        "{}",
        ran.out
    );
    assert!(
        ran.err
            .starts_with(&format!("error: Cannot listen on 127.0.0.1:{port}: ")),
        "{}",
        ran.err
    );
    // The pid cannot be written once the server listens.
    let dir = tempfile::tempdir().unwrap();
    let pid_file = Paths::new(dir.path()).pid_file();
    std::fs::create_dir_all(pid_file.join("inner")).unwrap();
    let port = free_port().to_string();
    let ran = hywarp(dir.path(), &[("PORT", &port)], "", &["start"]);
    assert!(ran.err.starts_with("error: Cannot write "), "{}", ran.err);
}

/// A free port below the ephemeral range, so the operating system does not
/// hand it to another socket between this check and the server's bind.
/// Each test process takes its own block of ports.
fn free_port() -> u16 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let base = 20_000 + (std::process::id() % 400) * 50;
    loop {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) % 50;
        let port = u16::try_from(base + n).unwrap();
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

/// `GET path` on a local port where a server listens, answered with the
/// status line and body.
fn get(port: u16, path: &str) -> String {
    use std::io::Read;
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

/// Runs `hywarp start` on a thread, checks `path` answers with `expected`,
/// then asks the server to stop and returns what it printed.
fn serve_once(home: &Path, env: &[(&str, &str)], path: &str, expected: &str) -> Ran {
    let port = free_port().to_string();
    let mut env: Vec<(String, String)> = env
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    env.push(("PORT".into(), port.clone()));
    let dir = home.to_path_buf();
    let server = std::thread::spawn(move || {
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        hywarp(&dir, &env, "", &["start"])
    });
    // The server writes its pid once it listens. Asking the port instead
    // would also reach whatever else holds it for a moment, such as the
    // listener another test process opens to see whether the port is free,
    // which closes at once and resets the connection.
    let pid_file = Paths::new(home).pid_file();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while !pid_file.exists() {
        if server.is_finished() {
            let ran = server.join().unwrap();
            panic!(
                "the server ended before it listened: {}{}",
                ran.out, ran.err
            );
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the server does not listen"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let answer = get(port.parse().unwrap(), path);
    assert!(
        answer.starts_with("HTTP/1.1 200") && answer.ends_with(expected),
        "{answer}"
    );
    std::fs::write(Paths::new(home).stop_file(), "").unwrap();
    server.join().unwrap()
}

#[test]
fn the_setup_wizard_in_the_foreground() {
    let dir = tempfile::tempdir().unwrap();
    let ran = serve_once(
        dir.path(),
        &[],
        "/api/v1/setup/status",
        r#"{"setup_required":true}"#,
    );
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out
            .starts_with("Setup required. Open http://127.0.0.1:"),
        "{}",
        ran.out
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_configured_server_in_the_foreground() {
    let t = installed().await;
    let home = t.dir.path().to_path_buf();
    let ran = tokio::task::spawn_blocking(move || {
        serve_once(&home, &[], "/readyz", r#"{"status":"ready"}"#)
    })
    .await
    .unwrap();
    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "", ""));
}

#[test]
fn the_background_service() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let binary = real_binary();
    let port = free_port().to_string();
    let home_env = home.display().to_string();
    // The server gets only this environment: its home, its port, where
    // coverage runs collect profiles, and on Windows SYSTEMROOT, without
    // which its networking does not start.
    let profile = std::env::var("LLVM_PROFILE_FILE").unwrap_or_default();
    let system_root = std::env::var("SYSTEMROOT").unwrap_or_default();
    let env = [
        ("PORT", port.as_str()),
        (HOME_ENV, home_env.as_str()),
        ("LLVM_PROFILE_FILE", profile.as_str()),
        ("SYSTEMROOT", system_root.as_str()),
    ];
    let service = |args: &[&str]| hywarp_full(home, &env, None, "", args, &binary);
    let ran = service(&["service", "start"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.starts_with("started (pid ") && ran.out.contains("Setup required."),
        "{}",
        ran.out
    );
    let ran = service(&["service", "start"]);
    assert!(
        ran.out.starts_with("already running (pid ") && !ran.out.contains("Setup required"),
        "{}",
        ran.out
    );
    let ran = service(&["service", "status"]);
    assert_eq!(ran.code, 0);
    assert!(
        ran.out.starts_with("running (pid ") && ran.out.contains("last log line: "),
        "{}",
        ran.out
    );
    let ran = service(&["service", "log", "-n", "2"]);
    assert_eq!(ran.out.lines().count(), 2, "{}", ran.out);
    let ran = service(&["service", "restart"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.starts_with("stopped (pid ") && ran.out.contains("\nstarted (pid "),
        "{}",
        ran.out
    );
    // Following the log ends when the server stops.
    let follower = {
        let (home, binary) = (home.to_path_buf(), binary.clone());
        std::thread::spawn(move || {
            hywarp_full(&home, &[], None, "", &["service", "log", "-f"], &binary)
        })
    };
    let ran = service(&["service", "stop"]);
    assert!(ran.out.starts_with("stopped (pid "), "{}", ran.out);
    let followed = follower.join().unwrap();
    assert_eq!(followed.code, 0);
    // Unix stops with SIGTERM, Windows with a stop request.
    let reason = if cfg!(unix) {
        "signal 15"
    } else {
        "stop request"
    };
    assert!(
        followed
            .out
            .contains(&format!("stopping reason=\"{reason}\"")),
        "{}",
        followed.out
    );
    let ran = service(&["service", "status"]);
    assert_eq!(ran.code, EXIT_NOT_RUNNING);
}
