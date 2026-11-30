// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

/// The environment variable that turns [`fixture_server`] into a server for
/// the folder it names, when this test binary is run by [`start`].
const FIXTURE: &str = "HYWARP_SERVICE_FIXTURE";
/// What the fixture does besides serving: `stubborn` ignores stop
/// requests, `idle` never takes the lock, `break` makes `run/` unreadable
/// once up, `break-on-stop` does so when asked to stop, `break-log` makes
/// the log unreadable and exits.
const FIXTURE_MODE: &str = "HYWARP_SERVICE_FIXTURE_MODE";

fn home() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[cfg(unix)]
fn chmod(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
fn is_root() -> bool {
    effective_uid() == Some(0)
}

/// This test binary, running only [`fixture_server`], with `mode`.
fn fixture(paths: &Paths, mode: &str) -> Spawn {
    let mut env: Vec<(String, String)> = std::env::vars().collect();
    env.push((FIXTURE.into(), paths.home().display().to_string()));
    env.push((FIXTURE_MODE.into(), mode.into()));
    Spawn {
        program: std::env::current_exe().unwrap(),
        args: [
            "tests::fixture_server",
            "--exact",
            "--ignored",
            "--nocapture",
        ]
        .map(OsString::from)
        .to_vec(),
        env,
    }
}

/// Not a test: the server [`start`] runs in the tests below.
#[test]
#[ignore = "run by the service tests as a child process"]
fn fixture_server() {
    let Ok(home) = std::env::var(FIXTURE) else {
        return;
    };
    let mode = std::env::var(FIXTURE_MODE).unwrap_or_default();
    let paths = Paths::new(home);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let mut signals = listen().unwrap();
        if mode == "idle" {
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
        if mode == "break-log" {
            #[cfg(unix)]
            chmod(&paths.log_file(), 0o000);
            std::process::exit(1);
        }
        let lock = hold(&paths).unwrap();
        lock.announce().unwrap();
        println!("up");
        if mode == "break" {
            #[cfg(unix)]
            chmod(&paths.run_dir(), 0o000);
        }
        if mode == "stubborn" || mode == "break" {
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
        let reason = signals.wait(&paths).await;
        if mode == "break-on-stop" {
            #[cfg(unix)]
            chmod(&paths.run_dir(), 0o000);
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        println!("stopped on {reason}");
        drop(lock);
    });
}

#[test]
fn paths() {
    let paths = Paths::new("/srv/app");
    assert_eq!(paths.home(), Path::new("/srv/app"));
    assert_eq!(paths.lock_file(), Path::new("/srv/app/run/hywarp.lock"));
    assert_eq!(paths.pid_file(), Path::new("/srv/app/run/hywarp.pid"));
    assert_eq!(paths.stop_file(), Path::new("/srv/app/run/hywarp.stop"));
    assert_eq!(paths.log_file(), Path::new("/srv/app/logs/hywarp.log"));
}

#[test]
fn messages() {
    let cases = [
        (
            Error::AlreadyRunning(Some(7)),
            "The server is already running (pid 7).",
        ),
        (
            Error::AlreadyRunning(None),
            "Another server is starting. Try again in a moment.",
        ),
        (
            Error::Starting,
            "Another server is starting. Try again in a moment.",
        ),
        (
            Error::ExitedEarly {
                code: None,
                tail: vec![],
            },
            "The server exited with a signal while starting.",
        ),
        (
            Error::ExitedEarly {
                code: Some(2),
                tail: vec!["a".into(), "b".into()],
            },
            "The server exited with code 2 while starting. Last log lines:\n  a\n  b",
        ),
        (
            Error::Timeout,
            "The server did not start in time and was stopped.",
        ),
        (
            Error::StillRunning(9),
            "Process 9 is still running after it was killed.",
        ),
        (
            Error::Io {
                action: "x".into(),
                source: io::Error::other("y"),
            },
            "Cannot x: y.",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
    }
    assert_eq!(Status::Running(Some(3)).to_string(), "running (pid 3)");
    assert_eq!(Status::Running(None).to_string(), "starting");
    assert_eq!(Status::Stopped.to_string(), "not running");
    assert_eq!(Started::Now(4).to_string(), "started (pid 4)");
    assert_eq!(
        Started::Already(Some(5)).to_string(),
        "already running (pid 5)"
    );
    assert_eq!(Started::Already(None).to_string(), "already starting");
    assert_eq!(Stopped::NotRunning.to_string(), "not running");
    assert_eq!(Stopped::Stopped(6).to_string(), "stopped (pid 6)");
    assert_eq!(
        Stopped::Killed(6).to_string(),
        "killed (pid 6) after it ignored the stop request"
    );
    assert_eq!(Shutdown::Signal(15).to_string(), "signal 15");
    assert_eq!(Shutdown::Requested.to_string(), "stop request");
    assert_eq!(
        format!(
            "{:?}",
            tokio_runtime().block_on(async { listen().unwrap() })
        ),
        "Signals"
    );
}

fn tokio_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn hold_and_release() {
    let dir = home();
    let paths = Paths::new(dir.path());
    assert_eq!(status(&paths).unwrap(), Status::Stopped);
    // A stop request and pid left by a crash.
    create_private_dir(&paths.run_dir()).unwrap();
    std::fs::write(paths.stop_file(), "").unwrap();
    let lock = hold(&paths).unwrap();
    assert!(!paths.stop_file().exists());
    // While starting there is no pid yet: nothing to signal.
    assert_eq!(status(&paths).unwrap(), Status::Running(None));
    assert!(matches!(stop(&paths, POLL), Err(Error::Starting)));
    assert!(matches!(hold(&paths), Err(Error::AlreadyRunning(None))));
    lock.announce().unwrap();
    let me = std::process::id();
    assert_eq!(status(&paths).unwrap(), Status::Running(Some(me)));
    assert!(matches!(hold(&paths), Err(Error::AlreadyRunning(Some(pid))) if pid == me));
    drop(lock);
    assert_eq!(status(&paths).unwrap(), Status::Stopped);
    assert!(!paths.pid_file().exists());
}

#[test]
fn stale_files_are_cleaned_when_stopped() {
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.run_dir()).unwrap();
    std::fs::write(paths.lock_file(), "").unwrap();
    std::fs::write(paths.pid_file(), "12345\n").unwrap();
    std::fs::write(paths.stop_file(), "").unwrap();
    assert_eq!(status(&paths).unwrap(), Status::Stopped);
    assert!(!paths.pid_file().exists());
    assert!(!paths.stop_file().exists());
}

#[test]
fn stale_pid_that_cannot_be_removed() {
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.run_dir()).unwrap();
    std::fs::write(paths.lock_file(), "").unwrap();
    std::fs::create_dir_all(paths.pid_file().join("inner")).unwrap();
    let err = status(&paths).unwrap_err();
    assert!(err.to_string().starts_with("Cannot remove "), "{err}");
}

#[test]
fn run_dir_that_cannot_be_created() {
    let dir = home();
    std::fs::write(dir.path().join("run"), "").unwrap();
    let err = hold(&Paths::new(dir.path())).unwrap_err();
    assert!(err.to_string().starts_with("Cannot create "), "{err}");
}

#[test]
fn lock_that_cannot_be_opened() {
    let dir = home();
    let paths = Paths::new(dir.path());
    std::fs::create_dir_all(paths.lock_file()).unwrap();
    let err = hold(&paths).unwrap_err();
    assert!(err.to_string().starts_with("Cannot open "), "{err}");
}

#[test]
fn stale_stop_file_that_cannot_be_removed() {
    let dir = home();
    let paths = Paths::new(dir.path());
    std::fs::create_dir_all(paths.stop_file().join("inner")).unwrap();
    let err = hold(&paths).unwrap_err();
    assert!(err.to_string().starts_with("Cannot remove "), "{err}");
}

#[test]
fn pid_that_cannot_be_written() {
    let dir = home();
    let paths = Paths::new(dir.path());
    std::fs::create_dir_all(paths.pid_file().join("inner")).unwrap();
    let err = hold(&paths).unwrap().announce().unwrap_err();
    assert!(err.to_string().starts_with("Cannot write "), "{err}");
}

#[cfg(unix)]
#[test]
fn unreadable_run_dir() {
    if is_root() {
        return;
    }
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.run_dir()).unwrap();
    std::fs::write(paths.lock_file(), "").unwrap();
    chmod(&paths.run_dir(), 0o000);
    let err = status(&paths);
    chmod(&paths.run_dir(), 0o700);
    assert!(err.unwrap_err().to_string().starts_with("Cannot open "));
}

#[test]
fn private_folders() {
    let dir = home();
    let run = dir.path().join("a/b");
    create_private_dir(&run).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&run).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}

#[test]
fn new_files_are_private() {
    // Only narrows what other tests in this process create, which they all
    // create private anyway.
    private_umask();
    let dir = home();
    let file = dir.path().join("file");
    std::fs::write(&file, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

/// One test for every trigger: signals reach the whole process, so two
/// tests listening at once would catch each other's.
#[test]
fn shutdown_triggers_end_the_wait() {
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.run_dir()).unwrap();
    let reason = tokio_runtime().block_on(async {
        let mut signals = listen().unwrap();
        let file = paths.stop_file();
        tokio::spawn(async move {
            tokio::time::sleep(POLL * 6).await;
            std::fs::write(file, "").unwrap();
        });
        signals.wait(&paths).await
    });
    assert_eq!(reason, Shutdown::Requested);
    #[cfg(unix)]
    {
        let me = rustix::process::getpid();
        for (sig, number) in [
            (rustix::process::Signal::TERM, 15),
            (rustix::process::Signal::INT, 2),
        ] {
            let reason = tokio_runtime().block_on(async {
                let mut signals = listen().unwrap();
                tokio::spawn(async move {
                    tokio::time::sleep(POLL).await;
                    rustix::process::kill_process(me, sig).unwrap();
                });
                signals.wait(&paths).await
            });
            assert_eq!(reason, Shutdown::Signal(number));
        }
    }
}

#[test]
fn start_status_stop() {
    let dir = home();
    let paths = Paths::new(dir.path());
    let started = start(&paths, &fixture(&paths, ""), Duration::from_secs(30)).unwrap();
    let Started::Now(pid) = started else {
        panic!("{started:?}");
    };
    assert_eq!(status(&paths).unwrap(), Status::Running(Some(pid)));
    let again = start(&paths, &fixture(&paths, ""), Duration::from_secs(30)).unwrap();
    assert_eq!(again, Started::Already(Some(pid)));
    assert_eq!(
        stop(&paths, Duration::from_secs(15)).unwrap(),
        Stopped::Stopped(pid)
    );
    assert_eq!(status(&paths).unwrap(), Status::Stopped);
    assert_eq!(stop(&paths, POLL).unwrap(), Stopped::NotRunning);
    let log = tail(&paths.log_file(), 100).unwrap().join("\n");
    assert!(log.contains("up"), "{log}");
    #[cfg(unix)]
    assert!(log.contains("stopped on signal 15"), "{log}");
}

#[test]
fn a_stubborn_server_is_killed() {
    let dir = home();
    let paths = Paths::new(dir.path());
    let Started::Now(pid) = start(
        &paths,
        &fixture(&paths, "stubborn"),
        Duration::from_secs(30),
    )
    .unwrap() else {
        panic!("not started");
    };
    assert_eq!(
        stop(&paths, Duration::from_millis(300)).unwrap(),
        Stopped::Killed(pid)
    );
    assert_eq!(status(&paths).unwrap(), Status::Stopped);
}

#[test]
fn a_server_that_exits_early_shows_its_log() {
    let dir = home();
    let paths = Paths::new(dir.path());
    let mut spawn = fixture(&paths, "");
    spawn.args = vec!["--no-such-flag".into()];
    let err = start(&paths, &spawn, Duration::from_secs(30)).unwrap_err();
    let Error::ExitedEarly { code, tail } = err else {
        panic!("{err:?}");
    };
    assert_ne!(code, Some(0));
    assert!(!tail.is_empty());
}

#[test]
fn a_server_that_never_comes_up_times_out() {
    let dir = home();
    let paths = Paths::new(dir.path());
    let err = start(&paths, &fixture(&paths, "idle"), Duration::from_millis(300)).unwrap_err();
    assert!(matches!(err, Error::Timeout), "{err:?}");
}

#[test]
fn a_program_that_cannot_run() {
    let dir = home();
    let paths = Paths::new(dir.path());
    let mut spawn = fixture(&paths, "");
    spawn.program = dir.path().join("missing");
    let err = start(&paths, &spawn, POLL).unwrap_err();
    assert!(err.to_string().starts_with("Cannot run "), "{err}");
}

#[test]
fn logs_that_cannot_be_opened() {
    let dir = home();
    let paths = Paths::new(dir.path());
    std::fs::write(dir.path().join("logs"), "").unwrap();
    let err = start(&paths, &fixture(&paths, ""), POLL).unwrap_err();
    assert!(err.to_string().starts_with("Cannot create "), "{err}");
    std::fs::remove_file(dir.path().join("logs")).unwrap();
    std::fs::create_dir_all(paths.log_file()).unwrap();
    let err = start(&paths, &fixture(&paths, ""), POLL).unwrap_err();
    assert!(err.to_string().starts_with("Cannot open "), "{err}");
}

#[test]
fn status_failing_while_stopped_is_reported() {
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.run_dir()).unwrap();
    std::fs::write(paths.lock_file(), "").unwrap();
    std::fs::create_dir_all(paths.pid_file().join("inner")).unwrap();
    assert!(start(&paths, &fixture(&paths, ""), POLL).is_err());
    assert!(stop(&paths, POLL).is_err());
    assert!(follow(&paths, 1, &mut Vec::new(), POLL).is_err());
}

#[cfg(unix)]
#[test]
fn status_failing_while_starting_is_reported() {
    if is_root() {
        return;
    }
    let dir = home();
    let paths = Paths::new(dir.path());
    let err = start(&paths, &fixture(&paths, "break"), Duration::from_secs(30));
    chmod(&paths.run_dir(), 0o700);
    assert!(err.unwrap_err().to_string().starts_with("Cannot open "));
}

#[cfg(unix)]
#[test]
fn status_failing_while_stopping_is_reported() {
    if is_root() {
        return;
    }
    let dir = home();
    let paths = Paths::new(dir.path());
    start(
        &paths,
        &fixture(&paths, "break-on-stop"),
        Duration::from_secs(30),
    )
    .unwrap();
    let err = stop(&paths, Duration::from_secs(15));
    chmod(&paths.run_dir(), 0o700);
    assert!(err.unwrap_err().to_string().starts_with("Cannot open "));
}

#[cfg(unix)]
#[test]
fn unreadable_log_after_an_early_exit_is_reported() {
    if is_root() {
        return;
    }
    let dir = home();
    let paths = Paths::new(dir.path());
    let err = start(
        &paths,
        &fixture(&paths, "break-log"),
        Duration::from_secs(30),
    )
    .unwrap_err();
    chmod(&paths.log_file(), 0o600);
    assert!(err.to_string().starts_with("Cannot read "), "{err}");
}

#[cfg(unix)]
#[test]
fn a_server_that_survives_the_kill() {
    let dir = home();
    let paths = Paths::new(dir.path());
    // This process holds the lock, but the pid file names a child, so the
    // lock outlives every signal.
    let lock = hold(&paths).unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["tests::fixture_server", "--exact", "--ignored"])
        .env(FIXTURE, dir.path())
        .env(FIXTURE_MODE, "idle")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    std::fs::write(paths.pid_file(), format!("{}\n", child.id())).unwrap();
    let err = stop(&paths, Duration::from_millis(200)).unwrap_err();
    assert!(
        matches!(err, Error::StillRunning(pid) if pid == child.id()),
        "{err:?}"
    );
    let _ = child.kill();
    let _ = child.wait();
    drop(lock);
}

#[cfg(unix)]
#[test]
fn pids_that_cannot_be_signalled() {
    let dir = home();
    let paths = Paths::new(dir.path());
    let lock = hold(&paths).unwrap();
    std::fs::write(paths.pid_file(), "0\n").unwrap();
    let err = stop(&paths, POLL).unwrap_err();
    assert_eq!(err.to_string(), "Cannot signal pid 0: invalid data.");
    if !is_root() {
        // Init belongs to root.
        std::fs::write(paths.pid_file(), "1\n").unwrap();
        let err = stop(&paths, POLL).unwrap_err();
        assert!(
            err.to_string().starts_with("Cannot signal pid 1: "),
            "{err}"
        );
    }
    drop(lock);
}

#[cfg(unix)]
#[test]
fn a_pid_that_is_already_gone() {
    let dir = home();
    let paths = Paths::new(dir.path());
    let lock = hold(&paths).unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let gone = child.id();
    child.wait().unwrap();
    std::fs::write(paths.pid_file(), format!("{gone}\n")).unwrap();
    // Nothing to signal, and this process keeps the lock.
    assert!(matches!(stop(&paths, POLL), Err(Error::StillRunning(pid)) if pid == gone));
    drop(lock);
}

#[test]
fn tails() {
    let dir = home();
    let log = dir.path().join("a.log");
    assert!(tail(&log, 3).unwrap().is_empty());
    std::fs::write(&log, "1\n2\n3\n4\n").unwrap();
    assert_eq!(tail(&log, 2).unwrap(), ["3", "4"]);
    assert_eq!(tail(&log, 10).unwrap(), ["1", "2", "3", "4"]);
    let err = tail(dir.path(), 1).unwrap_err();
    assert!(err.to_string().starts_with("Cannot read "), "{err}");
}

#[test]
fn follow_a_stopped_server() {
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.logs_dir()).unwrap();
    std::fs::write(paths.log_file(), "a\nb\nc\n").unwrap();
    let mut out = Vec::new();
    follow(&paths, 2, &mut out, POLL).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "b\nc\n");
}

#[test]
fn follow_until_the_server_stops() {
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.logs_dir()).unwrap();
    std::fs::write(paths.log_file(), "old\n").unwrap();
    let lock = hold(&paths).unwrap();
    let log = paths.log_file();
    let writer = std::thread::spawn(move || {
        sleep(POLL * 3);
        let mut file = OpenOptions::new().append(true).open(log).unwrap();
        writeln!(file, "new").unwrap();
        drop(lock);
    });
    let mut out = Vec::new();
    follow(&paths, 5, &mut out, POLL).unwrap();
    writer.join().unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "old\nnew\n");
}

/// Accepts `ok` writes, then fails.
struct Failing {
    ok: usize,
}

impl Write for Failing {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.ok == 0 {
            return Err(io::Error::other("gone"));
        }
        self.ok -= 1;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.ok == 0 {
            return Err(io::Error::other("gone"));
        }
        Ok(())
    }
}

#[test]
fn follow_errors() {
    let dir = home();
    let paths = Paths::new(dir.path());
    let err = follow(&paths, 1, &mut Vec::new(), POLL).unwrap_err();
    assert!(err.to_string().starts_with("Cannot open "), "{err}");
    create_private_dir(&paths.logs_dir()).unwrap();
    std::fs::write(paths.log_file(), "a\n").unwrap();
    let err = follow(&paths, 1, &mut Failing { ok: 0 }, POLL).unwrap_err();
    assert_eq!(err.to_string(), "Cannot write the log: gone.");
    let err = follow(&paths, 1, &mut Failing { ok: 1 }, POLL).unwrap_err();
    assert_eq!(err.to_string(), "Cannot write the log: gone.");
    assert!(Failing { ok: 1 }.flush().is_ok());
}

#[test]
fn rotation() {
    let dir = home();
    let log = dir.path().join("x.log");
    rotate(&log, 4, 3).unwrap();
    std::fs::write(&log, "abc").unwrap();
    rotate(&log, 4, 3).unwrap();
    assert!(log.exists());
    for round in ["1111", "2222", "3333", "4444"] {
        std::fs::write(&log, round).unwrap();
        rotate(&log, 4, 3).unwrap();
    }
    assert!(!log.exists());
    let read = |n: u32| std::fs::read_to_string(dir.path().join(format!("x.log.{n}"))).unwrap();
    assert_eq!(
        (read(1), read(2), read(3)),
        ("4444".into(), "3333".into(), "2222".into())
    );
    assert!(!dir.path().join("x.log.4").exists());
}

#[test]
fn rotation_errors() {
    let dir = home();
    let log = dir.path().join("x.log");
    std::fs::write(&log, "1234").unwrap();
    // x.log.2 cannot become x.log.3, a folder with something in it.
    std::fs::write(dir.path().join("x.log.2"), "old").unwrap();
    std::fs::create_dir_all(dir.path().join("x.log.3/inner")).unwrap();
    let err = rotate(&log, 4, 3).unwrap_err();
    assert!(err.to_string().starts_with("Cannot rotate "), "{err}");
    // x.log cannot become x.log.1.
    std::fs::create_dir_all(dir.path().join("x.log.1/inner")).unwrap();
    let err = rotate(&log, 4, 1).unwrap_err();
    assert!(err.to_string().starts_with("Cannot rotate "), "{err}");
}

#[cfg(unix)]
#[test]
fn rotation_of_an_unreadable_log() {
    if is_root() {
        return;
    }
    let dir = home();
    let inner = dir.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    chmod(&inner, 0o000);
    let err = rotate(&inner.join("x.log"), 4, 3);
    chmod(&inner, 0o700);
    assert!(err.unwrap_err().to_string().starts_with("Cannot check "));
}

#[test]
fn uid() {
    #[cfg(unix)]
    assert!(effective_uid().is_some());
    #[cfg(not(unix))]
    assert!(effective_uid().is_none());
}

#[test]
fn stale_stop_file_that_cannot_be_removed_while_stopped() {
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.run_dir()).unwrap();
    std::fs::write(paths.lock_file(), "").unwrap();
    std::fs::create_dir_all(paths.stop_file().join("inner")).unwrap();
    let err = status(&paths).unwrap_err();
    assert!(err.to_string().starts_with("Cannot remove "), "{err}");
}

#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_checked_for_rotation() {
    if is_root() {
        return;
    }
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.logs_dir()).unwrap();
    chmod(&paths.logs_dir(), 0o000);
    let err = start(&paths, &fixture(&paths, ""), POLL);
    chmod(&paths.logs_dir(), 0o700);
    assert!(err.unwrap_err().to_string().starts_with("Cannot check "));
}

#[cfg(unix)]
#[test]
fn status_failing_while_following_is_reported() {
    if is_root() {
        return;
    }
    let dir = home();
    let paths = Paths::new(dir.path());
    create_private_dir(&paths.logs_dir()).unwrap();
    std::fs::write(paths.log_file(), "a\n").unwrap();
    let lock = hold(&paths).unwrap();
    chmod(&paths.run_dir(), 0o000);
    let err = follow(&paths, 1, &mut Vec::new(), POLL);
    chmod(&paths.run_dir(), 0o700);
    drop(lock);
    assert!(err.unwrap_err().to_string().starts_with("Cannot open "));
}
