// SPDX-License-Identifier: AGPL-3.0-or-later

//! The real binary, run as a process: the server, the background service
//! and piped answers.

// Tests fail by panicking.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
#![allow(missing_docs)]

use std::io::{BufRead, BufReader, Read, Seek, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

const PASSWORD: &str = "correct horse battery";

/// The binary with an empty environment except `HYWARP_HOME` and the
/// variable coverage runs use to collect profiles from child processes.
fn hywarp(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hywarp"));
    command.env_clear().env("HYWARP_HOME", home);
    // Windows networking does not start without SYSTEMROOT.
    for key in ["LLVM_PROFILE_FILE", "SYSTEMROOT"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs `command` with its output in files rather than pipes: on Windows a
/// server started by `service start` inherits the handles of the command
/// that started it, and would keep a pipe open until it stops.
fn output(command: &mut Command) -> (Option<i32>, String, String) {
    let (mut stdout, mut stderr) = (tempfile::tempfile().unwrap(), tempfile::tempfile().unwrap());
    let status = command
        .stdout(stdout.try_clone().unwrap())
        .stderr(stderr.try_clone().unwrap())
        .status()
        .unwrap();
    let mut read = |file: &mut std::fs::File| {
        let mut bytes = Vec::new();
        file.seek(std::io::SeekFrom::Start(0)).unwrap();
        file.read_to_end(&mut bytes).unwrap();
        text(&bytes)
    };
    (status.code(), read(&mut stdout), read(&mut stderr))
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

/// `GET path`, answered with the status line and body.
fn get(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

/// Reads output lines until one contains `marker`; returns what was read.
fn read_until(out: &mut BufReader<ChildStdout>, marker: &str) -> String {
    let mut seen = String::new();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !seen.contains(marker) {
        assert!(Instant::now() < deadline, "no {marker:?} in {seen}");
        let mut line = String::new();
        assert_ne!(out.read_line(&mut line).unwrap(), 0, "output ended: {seen}");
        seen.push_str(&line);
    }
    seen
}

/// Asks a foreground server to stop and returns the rest of its output.
fn stop(home: &Path, mut child: Child, mut out: BufReader<ChildStdout>) -> String {
    std::fs::write(home.join("run/hywarp.stop"), "").unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "{status}");
    let mut rest = String::new();
    out.read_to_string(&mut rest).unwrap();
    rest
}

fn spawn(command: &mut Command) -> (Child, BufReader<ChildStdout>) {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let out = BufReader::new(child.stdout.take().unwrap());
    (child, out)
}

/// Runs `hywarp setup` with piped answers for `port`.
fn set_up(home: &Path, port: u16, extra: &str) {
    let mut child = hywarp(home)
        .arg("setup")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Server: default address, the port, default URL, no proxy; then the
    // default SQLite file; then the admin.
    let database = "sqlite\n\n";
    let answers =
        format!("\n{port}\n\n\n{database}Ada\nada@example.com\n{PASSWORD}\n{PASSWORD}\n\n");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(answers.as_bytes())
        .unwrap();
    let done = child.wait_with_output().unwrap();
    assert!(done.status.success(), "{}", text(&done.stdout));
    assert!(text(&done.stdout).contains("Setup complete."));
    if !extra.is_empty() {
        let env = home.join(".env");
        let mut file = std::fs::OpenOptions::new().append(true).open(env).unwrap();
        file.write_all(extra.as_bytes()).unwrap();
    }
}

#[test]
fn version_and_usage() {
    let dir = tempfile::tempdir().unwrap();
    let (code, out, _) = output(hywarp(dir.path()).arg("version"));
    assert_eq!(
        (code, out),
        (Some(0), format!("hywarp {}\n", env!("CARGO_PKG_VERSION")))
    );
    let (code, _, err) = output(hywarp(dir.path()).arg("no-such-command"));
    assert_eq!(code, Some(2));
    assert!(err.contains("unrecognized subcommand"));
}

#[cfg(unix)]
#[test]
fn environment_that_is_not_utf8_is_ignored() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let (code, out, err) = output(
        hywarp(dir.path())
            .args(["config", "check"])
            .env("DATABASE_URL", OsStr::from_bytes(b"\xff"))
            .env(OsStr::from_bytes(b"\xfe"), "x"),
    );
    assert_eq!(code, Some(0), "{err}");
    assert!(out.starts_with("No configuration"), "{out}");
}

#[cfg(unix)]
#[test]
fn files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    set_up(dir.path(), free_port(), "");
    for file in [".env", "data/hywarp.db"] {
        let mode = std::fs::metadata(dir.path().join(file))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{file} has mode {mode:o}");
    }
}

#[test]
fn the_setup_wizard_in_the_foreground() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let (child, mut out) = spawn(
        hywarp(dir.path())
            .arg("start")
            .env("PORT", port.to_string()),
    );
    let seen = read_until(&mut out, "listening");
    assert!(
        seen.starts_with(&format!(
            "Setup required. Open http://127.0.0.1:{port} in a browser"
        )),
        "{seen}"
    );
    let answer = get(port, "/api/v1/setup/status");
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with(r#"{"setup_required":true}"#), "{answer}");
    let rest = stop(dir.path(), child, out);
    assert!(rest.contains("stopping reason=\"stop request\""), "{rest}");
    assert!(rest.contains("stopped"), "{rest}");
}

#[test]
fn a_configured_server_in_the_foreground() {
    for (format, marker) in [("text", "listening"), ("json", r#""message":"listening""#)] {
        let dir = tempfile::tempdir().unwrap();
        let port = free_port();
        set_up(dir.path(), port, &format!("LOG_FORMAT={format}\n"));
        let (child, mut out) = spawn(&mut hywarp(dir.path()));
        read_until(&mut out, marker);
        assert!(get(port, "/readyz").ends_with(r#"{"status":"ready"}"#));
        let rest = stop(dir.path(), child, out);
        assert!(rest.contains("stopped"), "{rest}");
    }
}

#[test]
fn the_background_service() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let port = free_port().to_string();
    // Setup mode: the secret is shown where the operator is.
    let (code, out, err) = output(hywarp(home).args(["service", "start"]).env("PORT", &port));
    assert_eq!(code, Some(0), "{err}");
    assert!(out.starts_with("started (pid "), "{out}");
    assert!(out.contains("Setup required."), "{out}");
    let secret = out
        .lines()
        .find(|line| line.starts_with("    "))
        .unwrap()
        .trim()
        .to_string();
    let log = std::fs::read_to_string(home.join("logs/hywarp.log")).unwrap();
    assert!(
        log.contains(&secret),
        "the server uses the secret it was given"
    );
    // A second start finds it running and shows no new secret.
    let (code, out, _) = output(hywarp(home).args(["service", "start"]).env("PORT", &port));
    assert_eq!(code, Some(0));
    assert!(
        out.starts_with("already running (pid ") && !out.contains("Setup required"),
        "{out}"
    );
    let (code, out, _) = output(hywarp(home).args(["service", "status"]));
    assert_eq!(code, Some(0));
    assert!(
        out.starts_with("running (pid ") && out.contains("last log line: "),
        "{out}"
    );
    let (_, out, _) = output(hywarp(home).args(["service", "log", "-n", "1"]));
    assert_eq!(out.lines().count(), 1, "{out}");
    // Following the log ends when the server stops.
    let follower = hywarp(home)
        .args(["service", "log", "-f"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let (code, out, err) = output(hywarp(home).args(["service", "restart"]).env("PORT", &port));
    assert_eq!(code, Some(0), "{err}");
    assert!(
        out.starts_with("stopped (pid ") && out.contains("\nstarted (pid "),
        "{out}"
    );
    let (code, out, _) = output(hywarp(home).args(["service", "stop"]));
    assert_eq!(code, Some(0));
    assert!(out.starts_with("stopped (pid "), "{out}");
    // The restart may be too quick for the follower to notice, but this
    // stop is final.
    let followed = follower.wait_with_output().unwrap();
    assert!(followed.status.success());
    // Unix stops with SIGTERM, Windows with a stop request.
    let reason = if cfg!(unix) {
        "signal 15"
    } else {
        "stop request"
    };
    assert!(
        text(&followed.stdout).contains(&format!("stopping reason=\"{reason}\"")),
        "{}",
        text(&followed.stdout)
    );
    let (code, out, _) = output(hywarp(home).args(["service", "status"]));
    assert_eq!(code, Some(3));
    assert!(out.starts_with("not running\nlast log line: "), "{out}");
}
