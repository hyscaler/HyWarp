// SPDX-License-Identifier: AGPL-3.0-or-later

//! The self-managed service behind `hywarp start` and
//! `hywarp service start|status|log|restart|stop` (ADR 0002).
//!
//! The running server holds an exclusive lock on `run/hywarp.lock` for its
//! whole life. Holding the lock is what "running" means: a pid file left
//! behind by a crash is never mistaken for a live server. The pid lives in a
//! separate file, `run/hywarp.pid`, because Windows will not let another
//! process read a locked file. The server writes it only after it holds the
//! lock and removes it before letting go, and any command that finds the
//! lock free removes a pid file left by a crash while it holds the lock
//! itself, so only a live server's pid is ever signalled.
//!
//! Stopping is SIGTERM then SIGKILL on Unix. Windows has no SIGTERM, so
//! `stop` there leaves a request file, `run/hywarp.stop`, that the server
//! watches on every platform, then ends the process with `taskkill /F`
//! after the grace period.

use std::ffi::OsString;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// The lock file name inside `run/`.
pub const LOCK_FILE: &str = "hywarp.lock";
/// The pid file name inside `run/`.
pub const PID_FILE: &str = "hywarp.pid";
/// The stop request file name inside `run/`.
pub const STOP_FILE: &str = "hywarp.stop";
/// The log file name inside `logs/`.
pub const LOG_FILE: &str = "hywarp.log";
/// The log is rotated at `service start` once it reaches this size.
pub const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;
/// Rotated logs kept: `hywarp.log.1` to `hywarp.log.5`.
pub const KEEP_LOGS: u32 = 5;
/// How often waits check for a state change.
pub const POLL: Duration = Duration::from_millis(50);
/// How long [`hold`] retries, because `status` takes a shared lock for a
/// moment and must not make a starting server give up.
pub const LOCK_WAIT: Duration = Duration::from_millis(250);

/// Where the service keeps its files inside the installation folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    home: PathBuf,
}

impl Paths {
    /// Paths below `home`, the folder holding the binary.
    pub fn new(home: impl Into<PathBuf>) -> Paths {
        Paths { home: home.into() }
    }

    /// The installation folder itself.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// `run/`, holding the lock, pid and stop files.
    pub fn run_dir(&self) -> PathBuf {
        self.home.join("run")
    }

    /// `logs/`.
    pub fn logs_dir(&self) -> PathBuf {
        self.home.join("logs")
    }

    /// `run/hywarp.lock`.
    pub fn lock_file(&self) -> PathBuf {
        self.run_dir().join(LOCK_FILE)
    }

    /// `run/hywarp.pid`.
    pub fn pid_file(&self) -> PathBuf {
        self.run_dir().join(PID_FILE)
    }

    /// `run/hywarp.stop`.
    pub fn stop_file(&self) -> PathBuf {
        self.run_dir().join(STOP_FILE)
    }

    /// `logs/hywarp.log`.
    pub fn log_file(&self) -> PathBuf {
        self.logs_dir().join(LOG_FILE)
    }
}

/// Why a service command failed.
#[derive(Debug)]
pub enum Error {
    /// Another server holds the lock.
    AlreadyRunning(Option<u32>),
    /// The server is starting and has not written its pid yet.
    Starting,
    /// The spawned server exited before it was up.
    ExitedEarly {
        /// Its exit code, if it was not killed by a signal.
        code: Option<i32>,
        /// The last lines of the log.
        tail: Vec<String>,
    },
    /// The spawned server did not come up in time and was killed.
    Timeout,
    /// The server is still running after it was killed.
    StillRunning(u32),
    /// A file or process operation failed.
    Io {
        /// What was being done.
        action: String,
        /// The underlying error.
        source: io::Error,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::AlreadyRunning(Some(pid)) => {
                write!(f, "The server is already running (pid {pid}).")
            }
            Error::AlreadyRunning(None) | Error::Starting => {
                f.write_str("Another server is starting. Try again in a moment.")
            }
            Error::ExitedEarly { code, tail } => {
                let code = code.map_or("a signal".to_string(), |code| format!("code {code}"));
                let mut text = format!("The server exited with {code} while starting.");
                if !tail.is_empty() {
                    text.push_str(" Last log lines:");
                    for line in tail {
                        text.push_str("\n  ");
                        text.push_str(line);
                    }
                }
                f.write_str(&text)
            }
            Error::Timeout => f.write_str("The server did not start in time and was stopped."),
            Error::StillRunning(pid) => {
                write!(f, "Process {pid} is still running after it was killed.")
            }
            Error::Io { action, source } => write!(f, "Cannot {action}: {source}."),
        }
    }
}

impl std::error::Error for Error {}

fn io_error(action: impl fmt::Display) -> impl FnOnce(io::Error) -> Error {
    let action = action.to_string();
    move |source| Error::Io { action, source }
}

/// Whether a server is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// A server holds the lock; the pid is `None` while it starts.
    Running(Option<u32>),
    /// No server holds the lock.
    Stopped,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Status::Running(Some(pid)) => write!(f, "running (pid {pid})"),
            Status::Running(None) => f.write_str("starting"),
            Status::Stopped => f.write_str("not running"),
        }
    }
}

/// Reads the service state from the lock.
pub fn status(paths: &Paths) -> Result<Status, Error> {
    let path = paths.lock_file();
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Status::Stopped),
        Err(err) => return Err(io_error(format_args!("open {}", path.display()))(err)),
    };
    match file.try_lock_shared() {
        Ok(()) => {
            // Nobody holds the lock, and no server can take it while this
            // shared lock is held, so whatever a crash left behind can go.
            remove_if_present(&paths.pid_file())?;
            remove_if_present(&paths.stop_file())?;
            Ok(Status::Stopped)
        }
        // Any other locking error also counts as running, but without a
        // pid, so nothing is ever signalled on the strength of a guess.
        Err(err) => {
            let held = std::mem::discriminant(&err)
                == std::mem::discriminant(&std::fs::TryLockError::WouldBlock);
            Ok(Status::Running(held.then(|| read_pid(paths)).flatten()))
        }
    }
}

fn read_pid(paths: &Paths) -> Option<u32> {
    std::fs::read_to_string(paths.pid_file())
        .ok()
        .and_then(|text| text.trim().parse().ok())
}

fn remove_if_present(path: &Path) -> Result<(), Error> {
    match std::fs::remove_file(path) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => {
            Err(io_error(format_args!("remove {}", path.display()))(err))
        }
        _ => Ok(()),
    }
}

/// The lock, held for the life of the server, and the pid file it writes
/// once the server is up ([`PidLock::announce`]). The lock is released
/// when the process exits, however it exits.
#[derive(Debug)]
pub struct PidLock {
    _file: File,
    pid_file: PathBuf,
    run_dir: PathBuf,
}

impl PidLock {
    /// Writes this process's pid: the server is up. Until then [`status`]
    /// reports it running without a pid, so [`start`] keeps waiting and
    /// [`stop`] refuses to signal a server that is still starting.
    pub fn announce(&self) -> Result<(), Error> {
        let tmp = self.run_dir.join(format!("{PID_FILE}.tmp"));
        private_options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)
            .and_then(|mut tmp_file| {
                writeln!(tmp_file, "{}", std::process::id()).and_then(|()| tmp_file.sync_all())
            })
            .and_then(|()| std::fs::rename(&tmp, &self.pid_file))
            .map_err(io_error(format_args!("write {}", self.pid_file.display())))
    }
}

impl Drop for PidLock {
    fn drop(&mut self) {
        // The pid goes before the lock (fields drop after this body), so no
        // one reads this pid once the lock is free.
        let _ = std::fs::remove_file(&self.pid_file);
    }
}

/// Takes the lock for this process. Fails if another server has the lock.
pub fn hold(paths: &Paths) -> Result<PidLock, Error> {
    let path = paths.lock_file();
    create_private_dir(&paths.run_dir())?;
    let file = private_options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(io_error(format_args!("open {}", path.display())))?;
    let deadline = Instant::now() + LOCK_WAIT;
    while file.try_lock().is_err() {
        if Instant::now() >= deadline {
            // Held by another server; any other locking error also refuses
            // to start, which is the safe side.
            return Err(Error::AlreadyRunning(read_pid(paths)));
        }
        sleep(Duration::from_millis(10));
    }
    // A stop request left from an earlier run must not stop this one.
    remove_if_present(&paths.stop_file())?;
    Ok(PidLock {
        _file: file,
        pid_file: paths.pid_file(),
        run_dir: paths.run_dir(),
    })
}

/// File options that create files readable by their owner only.
fn private_options() -> OpenOptions {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

/// Creates `dir`, readable by its owner only.
pub fn create_private_dir(dir: &Path) -> Result<(), Error> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(dir)
        .map_err(io_error(format_args!("create {}", dir.display())))
}

/// Why the server stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shutdown {
    /// A signal (Unix) or console event (Windows), by number.
    Signal(i32),
    /// `service stop` left a stop request.
    Requested,
}

impl fmt::Display for Shutdown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Shutdown::Signal(number) => write!(f, "signal {number}"),
            Shutdown::Requested => f.write_str("stop request"),
        }
    }
}

/// The shutdown triggers a server listens to. Create them before [`hold`],
/// so a stop sent as soon as the pid is visible is caught rather than
/// killing the process. Needs a running tokio runtime.
pub struct Signals {
    #[cfg(unix)]
    term: tokio::signal::unix::Signal,
    #[cfg(unix)]
    int: tokio::signal::unix::Signal,
    #[cfg(windows)]
    ctrl_c: tokio::signal::windows::CtrlC,
    #[cfg(windows)]
    ctrl_break: tokio::signal::windows::CtrlBreak,
}

impl fmt::Debug for Signals {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Signals")
    }
}

/// Starts listening for shutdown signals.
pub fn listen() -> Result<Signals, Error> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let caught = signal(SignalKind::terminate())
            .and_then(|term| signal(SignalKind::interrupt()).map(|int| Signals { term, int }));
        caught.map_err(io_error("catch shutdown signals"))
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_c};
        let caught = ctrl_c()
            .and_then(|ctrl_c| ctrl_break().map(|ctrl_break| Signals { ctrl_c, ctrl_break }));
        caught.map_err(io_error("catch shutdown signals"))
    }
}

impl Signals {
    /// Waits for the next shutdown signal or stop request.
    pub async fn wait(&mut self, paths: &Paths) -> Shutdown {
        let requested = stop_requested(paths.stop_file());
        #[cfg(unix)]
        {
            tokio::select! {
                _ = self.term.recv() => Shutdown::Signal(15),
                _ = self.int.recv() => Shutdown::Signal(2),
                () = requested => Shutdown::Requested,
            }
        }
        #[cfg(windows)]
        {
            tokio::select! {
                _ = self.ctrl_c.recv() => Shutdown::Signal(0),
                _ = self.ctrl_break.recv() => Shutdown::Signal(1),
                () = requested => Shutdown::Requested,
            }
        }
    }
}

/// Resolves once the stop file appears, and removes it.
async fn stop_requested(path: PathBuf) {
    loop {
        if std::fs::remove_file(&path).is_ok() {
            return;
        }
        tokio::time::sleep(POLL * 4).await;
    }
}

/// The command `service start` runs in the background.
#[derive(Clone, Debug)]
pub struct Spawn {
    /// The program, normally this binary.
    pub program: PathBuf,
    /// Its arguments, normally `start`.
    pub args: Vec<OsString>,
    /// Its whole environment.
    pub env: Vec<(String, String)>,
}

/// What `service start` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    /// A new server is up.
    Now(u32),
    /// A server was already running.
    Already(Option<u32>),
}

impl fmt::Display for Started {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Started::Now(pid) => write!(f, "started (pid {pid})"),
            Started::Already(Some(pid)) => write!(f, "already running (pid {pid})"),
            Started::Already(None) => f.write_str("already starting"),
        }
    }
}

/// Starts `spawn` in the background with output to the log, and waits until
/// it announces its pid, exits, or `timeout` passes.
pub fn start(paths: &Paths, spawn: &Spawn, timeout: Duration) -> Result<Started, Error> {
    if let Status::Running(pid) = status(paths)? {
        return Ok(Started::Already(pid));
    }
    let log_path = paths.log_file();
    create_private_dir(&paths.logs_dir())?;
    rotate(&log_path, MAX_LOG_BYTES, KEEP_LOGS)?;
    let (log, log_err) = private_options()
        .create(true)
        .append(true)
        .open(&log_path)
        .and_then(|log| log.try_clone().map(|err| (log, err)))
        .map_err(io_error(format_args!("open {}", log_path.display())))?;
    let mut command = Command::new(&spawn.program);
    command
        .args(&spawn.args)
        .env_clear()
        .envs(spawn.env.iter().map(|(k, v)| (k, v)))
        .current_dir(paths.home())
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(log_err);
    detach(&mut command);
    let mut child = command
        .spawn()
        .map_err(io_error(format_args!("run {}", spawn.program.display())))?;
    let outcome = wait_for_server(paths, &mut child, &log_path, timeout);
    if outcome.is_err() {
        // Never leave a half-started server behind.
        let _ = child.kill();
        let _ = child.wait();
    }
    outcome
}

/// Its own process group, so Ctrl-C in this terminal does not reach it.
#[cfg(unix)]
fn detach(command: &mut Command) {
    std::os::unix::process::CommandExt::process_group(command, 0);
}

/// No console, and its own process group, so closing this console does not
/// end it.
#[cfg(windows)]
fn detach(command: &mut Command) {
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    std::os::windows::process::CommandExt::creation_flags(
        command,
        DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
    );
}

fn wait_for_server(
    paths: &Paths,
    child: &mut std::process::Child,
    log_path: &Path,
    timeout: Duration,
) -> Result<Started, Error> {
    let deadline = Instant::now() + timeout;
    loop {
        // A failed check counts as "still running"; the deadline still holds.
        if let Ok(Some(exit)) = child.try_wait() {
            return Err(Error::ExitedEarly {
                code: exit.code(),
                tail: tail(log_path, 20)?,
            });
        }
        if status(paths)? == Status::Running(Some(child.id())) {
            return Ok(Started::Now(child.id()));
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        sleep(POLL);
    }
}

/// What `service stop` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// Nothing was running.
    NotRunning,
    /// The server shut down when asked.
    Stopped(u32),
    /// The server ignored the request for the grace period and was killed.
    Killed(u32),
}

impl fmt::Display for Stopped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stopped::NotRunning => f.write_str("not running"),
            Stopped::Stopped(pid) => write!(f, "stopped (pid {pid})"),
            Stopped::Killed(pid) => {
                write!(f, "killed (pid {pid}) after it ignored the stop request")
            }
        }
    }
}

/// Asks the server to stop, waits up to `grace`, then kills it.
pub fn stop(paths: &Paths, grace: Duration) -> Result<Stopped, Error> {
    let pid = match status(paths)? {
        Status::Stopped => return Ok(Stopped::NotRunning),
        Status::Running(None) => return Err(Error::Starting),
        Status::Running(Some(pid)) => pid,
    };
    for (force, outcome) in [(false, Stopped::Stopped(pid)), (true, Stopped::Killed(pid))] {
        end(paths, pid, force)?;
        if wait_until_stopped(paths, grace)? {
            return Ok(outcome);
        }
    }
    Err(Error::StillRunning(pid))
}

/// Asks the server to stop (SIGTERM), or with `force` kills it (SIGKILL).
#[cfg(unix)]
fn end(_: &Paths, pid: u32, force: bool) -> Result<(), Error> {
    use rustix::process::{Pid, Signal, kill_process};
    let failed = |source: io::Error| Error::Io {
        action: format!("signal pid {pid}"),
        source,
    };
    let target = i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .ok_or_else(|| failed(io::Error::from(io::ErrorKind::InvalidData)))?;
    let sig = if force { Signal::KILL } else { Signal::TERM };
    match kill_process(target, sig) {
        // Already gone.
        Err(rustix::io::Errno::SRCH) => Ok(()),
        other => other.map_err(|err| failed(err.into())),
    }
}

/// Asks the server to stop through the stop file, or with `force` ends it
/// with `taskkill /F`.
#[cfg(windows)]
fn end(paths: &Paths, pid: u32, force: bool) -> Result<(), Error> {
    if force {
        // taskkill fails when the process is already gone, which is the goal.
        return Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(drop)
            .map_err(io_error(format_args!("kill pid {pid}")));
    }
    let path = paths.stop_file();
    private_options()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .map(drop)
        .map_err(io_error(format_args!("write {}", path.display())))
}

fn wait_until_stopped(paths: &Paths, timeout: Duration) -> Result<bool, Error> {
    let deadline = Instant::now() + timeout;
    loop {
        if status(paths)? == Status::Stopped {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        sleep(POLL);
    }
}

/// The last `lines` lines of a log file; empty if it does not exist.
pub fn tail(path: &Path, lines: usize) -> Result<Vec<String>, Error> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(io_error(format_args!("read {}", path.display()))(err)),
    };
    Ok(last_lines(&bytes, lines))
}

fn last_lines(bytes: &[u8], lines: usize) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let all: Vec<&str> = text.lines().collect();
    let skip = all.len().saturating_sub(lines);
    all.into_iter().skip(skip).map(String::from).collect()
}

/// Prints the last `lines` lines of the log, then everything appended to it
/// until the server stops. Both come from one open file, so no line written
/// in between is lost.
pub fn follow(
    paths: &Paths,
    lines: usize,
    out: &mut dyn Write,
    poll: Duration,
) -> Result<(), Error> {
    let path = paths.log_file();
    let mut file = File::open(&path).map_err(io_error(format_args!("open {}", path.display())))?;
    // The log is bounded by rotation, so reading it whole is fine.
    let mut buf = Vec::new();
    let _ = file.read_to_end(&mut buf);
    let mut start = String::new();
    for line in last_lines(&buf, lines) {
        start.push_str(&line);
        start.push('\n');
    }
    out.write_all(start.as_bytes())
        .map_err(io_error("write the log"))?;
    loop {
        // Checked before reading, so lines written just before the stop are
        // still copied.
        let stopped = status(paths)? == Status::Stopped;
        buf.clear();
        // A failed read shows as no new output; the next poll tries again.
        let _ = file.read_to_end(&mut buf);
        out.write_all(&buf)
            .and_then(|()| out.flush())
            .map_err(io_error("write the log"))?;
        if stopped {
            return Ok(());
        }
        sleep(poll);
    }
}

/// Renames `log` to `log.1` (and `log.1` to `log.2` and so on, dropping the
/// oldest) once it reaches `max_bytes`.
pub fn rotate(log: &Path, max_bytes: u64, keep: u32) -> Result<(), Error> {
    let size = match std::fs::metadata(log) {
        Ok(metadata) => metadata.len(),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(io_error(format_args!("check {}", log.display()))(err)),
    };
    if size < max_bytes {
        return Ok(());
    }
    let numbered = |n: u32| {
        let mut name = log.as_os_str().to_owned();
        name.push(format!(".{n}"));
        PathBuf::from(name)
    };
    for n in (1..keep).rev() {
        match std::fs::rename(numbered(n), numbered(n + 1)) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => {
                return Err(io_error(format_args!("rotate {}", log.display()))(err));
            }
            _ => {}
        }
    }
    std::fs::rename(log, numbered(1)).map_err(io_error(format_args!("rotate {}", log.display())))
}

/// The effective user id of this process; `None` where there is no such
/// thing (Windows).
pub fn effective_uid() -> Option<u32> {
    #[cfg(unix)]
    {
        Some(rustix::process::geteuid().as_raw())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Makes every file and folder this process creates private to its user
/// (umask 077), including ones made by libraries such as the SQLite
/// database. Does nothing on Windows, where new files inherit the folder's
/// access list.
pub fn private_umask() {
    #[cfg(unix)]
    {
        rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    }
}

#[cfg(test)]
mod tests;
