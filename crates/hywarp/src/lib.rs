// SPDX-License-Identifier: AGPL-3.0-or-later

//! The `hywarp` command line. `main.rs` only gathers the process arguments,
//! environment, folder and terminal and calls [`run`], so every command is
//! testable in process.

use std::collections::HashMap;
use std::ffi::OsString;
use std::future::Future;
use std::io::{self, BufRead, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, Subcommand};
use hywarp_config::{Config, LogFormat, ScreenRule};
use hywarp_db::Db;
use hywarp_http::{App, Ready, Runtime};
use hywarp_service::{Paths, Spawn, Started, Status};
use hywarp_setup::{Answers, FieldErrors};

/// How long `service start` waits for the server to come up.
pub const START_TIMEOUT: Duration = Duration::from_secs(30);
/// How long `service stop` waits before it kills the server.
pub const STOP_GRACE: Duration = Duration::from_secs(15);
/// Exit code of `service status` when nothing runs, as in LSB init scripts.
pub const EXIT_NOT_RUNNING: u8 = 3;
/// Overrides the installation folder, which is otherwise the binary's.
pub const HOME_ENV: &str = "HYWARP_HOME";
/// Carries the setup access secret from `service start` to the server it
/// starts, so the operator sees the secret in their terminal.
pub const SETUP_SECRET_ENV: &str = "HYWARP_SETUP_SECRET";
/// How often expired sessions are removed.
pub const SWEEP_EVERY: Duration = Duration::from_secs(3600);
/// The SQLite file the setup wizards suggest, relative to the home folder.
pub const DEFAULT_SQLITE: &str = "data/hywarp.db";

const NOT_SET_UP: &str = "This installation is not set up yet. Run `hywarp setup`, or start the server \
                          and finish the setup wizard in a browser.";

#[derive(Debug, Parser)]
#[command(name = "hywarp", about = "HyWarp web application")]
struct Cli {
    /// With no command, `start`.
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print the version.
    Version,
    /// Run the server in the foreground. Without a configuration it serves
    /// the setup wizard.
    Start,
    /// Answer the setup questions in the terminal instead of a browser.
    Setup,
    /// Apply database migrations and exit. `start` does this too.
    Migrate,
    /// Run the server as a background service.
    Service {
        #[command(subcommand)]
        command: ServiceCommand,
    },
    /// Inspect configuration.
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Account recovery, and erasing a visitor's clicks.
    Admin {
        #[command(subcommand)]
        command: AdminCommand,
    },
}

#[derive(Debug, Subcommand)]
enum ServiceCommand {
    /// Start the server in the background.
    Start,
    /// Stop the server, killing it after a grace period.
    Stop,
    /// Stop, then start.
    Restart,
    /// Show whether the server runs and its last log line. Exits with 3
    /// when it does not run.
    Status,
    /// Print the last log lines.
    Log {
        /// How many lines.
        #[arg(short = 'n', long, default_value_t = 20)]
        lines: usize,
        /// Keep printing new lines until the server stops.
        #[arg(short, long)]
        follow: bool,
    },
}

#[derive(Debug, Subcommand)]
enum ConfigCommand {
    /// Load .env and the environment, and report problems without starting.
    Check {
        /// Folder holding .env. Defaults to the installation folder.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
enum AdminCommand {
    /// Set a new password for an account and end all of its sessions.
    ResetPassword {
        /// The account's email.
        email: String,
        /// Also turn off two-factor sign-in, for a lost authenticator.
        #[arg(long)]
        disable_totp: bool,
    },
    /// Delete every click row detailed analytics kept of one visitor's
    /// address. The daily click counts stay.
    EraseVisitor {
        /// The visitor's IPv4 or IPv6 address.
        #[arg(long)]
        address: String,
    },
}

/// Where answers to questions come from.
pub trait Input {
    /// The next line, without its line ending; `UnexpectedEof` at the end.
    fn line(&mut self) -> io::Result<String>;
    /// A line that is not echoed when the input is a terminal.
    fn secret(&mut self) -> io::Result<String>;
}

/// Answers read line by line, as from a pipe. Secrets are plain lines.
pub struct Lines(pub Box<dyn BufRead>);

impl std::fmt::Debug for Lines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Lines")
    }
}

impl Input for Lines {
    fn line(&mut self) -> io::Result<String> {
        let mut line = String::new();
        self.0.read_line(&mut line).and_then(|read| {
            (read > 0)
                .then(|| line.trim_end_matches(['\r', '\n']).to_string())
                .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))
        })
    }

    fn secret(&mut self) -> io::Result<String> {
        self.line()
    }
}

/// What the process needs from the outside world.
pub struct Context<'a> {
    /// Command line arguments, including the program name.
    pub args: Vec<OsString>,
    /// Environment variables that are valid UTF-8.
    pub env: HashMap<String, String>,
    /// The installation folder.
    pub home: PathBuf,
    /// The effective user id, where there is one.
    pub euid: Option<u32>,
    /// The program `service start` runs in the background, and its
    /// arguments: this binary and `start`.
    pub server: (PathBuf, Vec<OsString>),
    /// Standard input.
    pub input: &'a mut dyn Input,
    /// Standard output.
    pub out: &'a mut dyn Write,
    /// Standard error.
    pub err: &'a mut dyn Write,
}

/// The installation folder: `HYWARP_HOME`, or the folder holding `exe`.
pub fn home(env: &HashMap<String, String>, exe: &Path) -> PathBuf {
    env.get(HOME_ENV).map_or_else(
        || exe.parent().map(Path::to_path_buf).unwrap_or_default(),
        PathBuf::from,
    )
}

/// `path` without the `\\?\` prefix that `canonicalize` gives Windows drive
/// paths. In such a verbatim path `/` is not a separator, so a file joined
/// below it, such as `data/hywarp.db`, would not open. Other paths are
/// returned as they are.
pub fn plain_path(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// Runs one command and returns the process exit code.
pub fn run(ctx: Context<'_>) -> u8 {
    let Context {
        args,
        env,
        home,
        euid,
        server,
        input,
        out,
        err: err_out,
    } = ctx;
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(err) => {
            let stream = if err.use_stderr() { err_out } else { out };
            // Nothing useful can be done if the terminal is gone.
            let _ = write!(stream, "{}", err.render());
            return u8::try_from(err.exit_code()).unwrap_or(2);
        }
    };
    let site = Site {
        paths: Paths::new(&home),
        env: &env,
        euid,
        server: &server,
    };
    let result = match cli.command.unwrap_or(Command::Start) {
        Command::Version => Ok(Reply::text(version())),
        Command::Config {
            command: ConfigCommand::Check { dir },
        } => config_check(dir.as_deref().unwrap_or(&home), &env).map(Reply::text),
        Command::Start => serve(&site, out),
        Command::Setup => {
            let mut term = Term::new(input, &mut *out);
            block(setup_wizard(&site, &mut term)).map(Reply::text)
        }
        Command::Migrate => block(migrate(&site)).map(Reply::text),
        Command::Admin {
            command:
                AdminCommand::ResetPassword {
                    email,
                    disable_totp,
                },
        } => {
            let mut term = Term::new(input, &mut *out);
            block(reset_password(&site, &mut term, &email, disable_totp)).map(Reply::text)
        }
        Command::Admin {
            command: AdminCommand::EraseVisitor { address },
        } => block(erase_visitor(&site, &address)).map(Reply::text),
        Command::Service { command } => service(command, &site, out),
    };
    let written = result.and_then(|reply| {
        out.write_all(reply.text.as_bytes())
            .and_then(|()| out.flush())
            .map(|()| reply.code)
            .map_err(failed("Cannot write the output".into()))
    });
    match written {
        Ok(code) => code,
        Err(message) => {
            let _ = writeln!(err_out, "error: {message}");
            1
        }
    }
}

/// The parts of the context the commands use.
struct Site<'a> {
    paths: Paths,
    env: &'a HashMap<String, String>,
    euid: Option<u32>,
    server: &'a (PathBuf, Vec<OsString>),
}

/// Text for standard output and the exit code.
struct Reply {
    text: String,
    code: u8,
}

impl Reply {
    fn text(text: String) -> Reply {
        Reply { text, code: 0 }
    }
}

/// Formats an I/O failure with what was being done.
fn failed(context: String) -> impl FnOnce(io::Error) -> String {
    move |err| format!("{context}: {err}.")
}

fn config_error(err: hywarp_config::ConfigError) -> String {
    err.to_string()
}

fn service_error(err: hywarp_service::Error) -> String {
    err.to_string()
}

fn crypto_error(err: hywarp_auth::CryptoError) -> String {
    format!("Cannot make a secret: {err}.")
}

/// Runs `future` to completion on a new runtime.
fn block<T>(future: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(failed("Cannot start the async runtime".into()))
        .and_then(|runtime| runtime.block_on(future))
}

fn version() -> String {
    format!("hywarp {}\n", env!("CARGO_PKG_VERSION"))
}

fn config_check(dir: &Path, env: &HashMap<String, String>) -> Result<String, String> {
    let config = hywarp_config::load(dir, env).map_err(config_error)?;
    config.map_or_else(
        || {
            Ok(format!(
                "No configuration in {}: the server will start the setup wizard.\n",
                dir.display()
            ))
        },
        // The GeoIP database is opened as the server would open it, so a
        // file it cannot read is found here.
        |config| hywarp_http::Geo::configured(&config).map(|geo| describe(&config, geo.as_deref())),
    )
}

/// What is kept of each click, in a line.
fn describe_analytics(config: &Config, geo: Option<&hywarp_http::Geo>) -> String {
    let analytics = &config.analytics;
    if !analytics.detailed {
        return "daily counters only".into();
    }
    let location = match (geo, &analytics.geoip_download, &analytics.maxmind) {
        (Some(geo), _, _) => format!("location from a {} database", geo.kind()),
        (None, Some(dir), None) => format!(
            "location from DB-IP's free database, downloaded to {} and refreshed monthly",
            dir.display()
        ),
        (None, Some(dir), Some(maxmind)) => format!(
            "location from MaxMind's GeoLite2 City, downloaded to {} with account {} and license key ***, refreshed when MaxMind publishes",
            dir.display(),
            maxmind.account_id
        ),
        (None, None, _) => "no location".to_string(),
    };
    format!(
        "a row per click with address and user agent (shown to nobody), kept {} days, \
         {location}",
        analytics.retention_days
    )
}

/// Where the installation's own pages come from, and its privacy policy
/// (ADR 0027), in two lines.
fn describe_pages(config: &Config) -> String {
    let pages = &config.pages;
    let folder = match &pages.public_dir {
        None => "off".to_string(),
        Some(dir) if !dir.is_dir() => {
            format!("{} (not there, so nothing is served)", dir.display())
        }
        Some(dir) => {
            let scripts = if pages.scripts {
                "scripts of this origin run"
            } else {
                "no scripts"
            };
            format!("{}, {scripts}", dir.display())
        }
    };
    let privacy = pages.privacy_url.as_deref().unwrap_or("not set");
    format!("Public pages: {folder}\nPrivacy policy: {privacy}\n")
}

/// The settings a privacy policy describes, in one block an operator can
/// copy (ADR 0022, ADR 0028).
fn describe_privacy(config: &Config) -> String {
    let analytics = &config.analytics;
    let audit = &config.audit;
    let collected = if analytics.detailed {
        let screen = match analytics.screen {
            ScreenRule::OutsideEurope => {
                "outside-europe: read only from visitors the GeoIP database places outside \
                 the EEA, the United Kingdom and Switzerland; an unknown place counts as Europe"
            }
            ScreenRule::Everywhere => {
                "everywhere: read from every browser, which needs a consent basis of your own"
            }
            ScreenRule::Never => "never: read from no visitor",
        };
        let signals = if analytics.honour_gpc {
            "honoured: a click with Sec-GPC: 1 or DNT: 1 is counted and keeps no row"
        } else {
            "ignored"
        };
        format!(
            "  Detailed analytics: on, a row per click\n\
             \x20 Screen size: {screen}\n\
             \x20 Privacy signals: {signals}\n"
        )
    } else {
        "  Detailed analytics: off, daily counters only\n".to_string()
    };
    format!(
        "Privacy:\n\
         {collected}\
         \x20 Click rows: deleted after {rows}\n\
         \x20 Addresses and user agents of click rows: blanked after {identifiers}\n\
         \x20 Audit events: deleted after {events}\n\
         \x20 Addresses of audit events: cleared after {ips}\n",
        rows = period(analytics.retention_days),
        identifiers = period(analytics.identifier_days),
        events = period(audit.retention_days),
        ips = period(audit.ip_days),
    )
}

/// A number of days in words: `1 day`, `30 days`.
fn period(days: u32) -> String {
    if days == 1 {
        "1 day".into()
    } else {
        format!("{days} days")
    }
}

/// A summary that is safe to show: no passwords.
fn describe(config: &Config, geo: Option<&hywarp_http::Geo>) -> String {
    let server = &config.server;
    let format = match config.log_format {
        LogFormat::Json => "json",
        LogFormat::Text => "text",
    };
    let proxy = if server.behind_proxy {
        " behind a proxy"
    } else {
        ""
    };
    let captcha = config.captcha.as_ref().map_or_else(
        || "off".to_string(),
        |captcha| {
            format!(
                "{}, site key {}, secret key ***",
                captcha.provider.as_str(),
                captcha.site_key
            )
        },
    );
    format!(
        "Configuration OK\n\
         Database: {database}\n\
         Listen: {address}{proxy}\n\
         Public URL: {url}\n\
         Logs: {format}, level {level}\n\
         Sessions last {hours} hours without use\n\
         CAPTCHA: {captcha}\n\
         Analytics: {analytics}\n\
         {pages}\
         {privacy}",
        analytics = describe_analytics(config, geo),
        pages = describe_pages(config),
        privacy = describe_privacy(config),
        database = config.database.masked(),
        address = SocketAddr::new(server.bind_host, server.port),
        url = server.public_url.as_str(),
        level = config.log_level,
        hours = config.session_ttl.as_secs() / 3600,
    )
}

/// The server refuses root: a compromise would own the whole machine.
fn refuse_root(euid: Option<u32>) -> Result<(), String> {
    match euid {
        Some(0) => Err("Refusing to run as root. Run hywarp as an unprivileged user.".into()),
        _ => Ok(()),
    }
}

/// The configuration of an installation that is set up.
fn server_config(site: &Site<'_>) -> Result<Config, String> {
    refuse_root(site.euid)?;
    let loaded = hywarp_config::load(site.paths.home(), site.env).map_err(config_error)?;
    loaded.ok_or_else(|| NOT_SET_UP.to_string())
}

/// Connects and applies migrations.
async fn open(config: &Config) -> Result<Db, String> {
    let db = Db::connect(&config.database)
        .await
        .map_err(|err| format!("Cannot connect to the database: {err}."))?;
    match db.migrate().await {
        Ok(()) => Ok(db),
        Err(err) => {
            db.close().await;
            Err(format!("Cannot migrate the database: {err}."))
        }
    }
}

/// A SQLite database serves one server (docs/adr/0024-several-instances.md):
/// the server holds an exclusive lock on `<file>.lock` beside it while it
/// runs, so a second server on the same file, from another folder, stops
/// with a message instead of sharing it. `None` for a database server.
fn sqlite_lock(database: &hywarp_config::Database) -> Result<Option<std::fs::File>, String> {
    let Some(path) = database.url().expose().strip_prefix("sqlite://") else {
        return Ok(None);
    };
    let lock = format!("{path}.lock");
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock)
        .and_then(|file| file.try_lock().map(|()| file).map_err(io::Error::from))
        .map(Some)
        .map_err(|_| {
            format!(
                "Cannot lock {lock}: another HyWarp server uses this SQLite database. \
                 SQLite serves one server; run several on PostgreSQL (docs/DEPLOYMENT.md)."
            )
        })
}

/// Where the setup wizard listens: `BIND_HOST` and `PORT` from the
/// environment, or their defaults. Also returns the URL to open.
fn setup_address(env: &HashMap<String, String>) -> Result<(SocketAddr, String), String> {
    let host = match env.get("BIND_HOST") {
        Some(host) => host
            .parse()
            .map_err(|_| "BIND_HOST must be an IP address.".to_string())?,
        None => IpAddr::V4(Ipv4Addr::LOCALHOST),
    };
    let port = match env.get("PORT") {
        Some(port) => hywarp_config::parse_port(port).map_err(|err| format!("PORT {err}."))?,
        None => hywarp_config::DEFAULT_PORT,
    };
    Ok((
        SocketAddr::new(host, port),
        hywarp_config::default_public_url(host, port),
    ))
}

/// Where the setup wizard listens, the URL to open and the access secret:
/// the one `service start` passed down, or a new one.
fn setup_access(env: &HashMap<String, String>) -> Result<(SocketAddr, String, String), String> {
    setup_address(env).and_then(|(address, url)| {
        let secret = match env
            .get(SETUP_SECRET_ENV)
            .filter(|secret| !secret.is_empty())
        {
            Some(secret) => Ok(secret.clone()),
            None => hywarp_auth::new_token().map_err(crypto_error),
        };
        secret.map(|secret| (address, url, secret))
    })
}

fn setup_banner(url: &str, secret: &str) -> String {
    format!(
        "Setup required. Open {url} in a browser and enter this one-time access secret:\n\n    \
         {secret}\n\nOr stop the server and run `hywarp setup` to answer the questions in the terminal.\n"
    )
}

fn init_logging(config: Option<&Config>) {
    use tracing_subscriber::EnvFilter;
    let (format, level) = config.map_or((LogFormat::Text, "info"), |config| {
        (config.log_format, config.log_level.as_str())
    });
    let filter = EnvFilter::try_new(level).unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(io::stdout);
    // A second call in the same process keeps the first subscriber.
    let _ = match format {
        LogFormat::Json => builder.json().try_init(),
        LogFormat::Text => builder.try_init(),
    };
}

/// `hywarp start`: serves until a signal or stop request.
fn serve(site: &Site<'_>, out: &mut dyn Write) -> Result<Reply, String> {
    refuse_root(site.euid)?;
    let config = hywarp_config::load(site.paths.home(), site.env).map_err(config_error)?;
    init_logging(config.as_ref());
    let lock = hywarp_service::hold(&site.paths).map_err(service_error)?;
    let served = block(run_server(site, config, out, &lock));
    // Every log line is written before the lock is released, so whoever
    // sees the server stopped also sees the whole log.
    drop(lock);
    served.map(|()| Reply::text(String::new()))
}

/// Binds `address`, waiting up to two seconds while it is in use: a server
/// that was just stopped, by a restart for one, can hold it a moment longer.
async fn bind(address: SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    let mut tries = 0;
    loop {
        match tokio::net::TcpListener::bind(address).await {
            Err(err) if err.kind() == std::io::ErrorKind::AddrInUse && tries < 20 => {
                tries += 1;
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            bound => return bound,
        }
    }
}

async fn run_server(
    site: &Site<'_>,
    config: Option<Config>,
    out: &mut dyn Write,
    lock: &hywarp_service::PidLock,
) -> Result<(), String> {
    // The lock of a SQLite database is held until the server stops.
    let (app, address, _sqlite_lock) = match config {
        Some(config) => {
            // A GeoIP database the administrator named that cannot be read
            // stops the start: they expect locations (ADR 0022). One the
            // server downloads is fetched and loaded in the background, and
            // a failure there is only logged.
            let geo = hywarp_http::Geo::configured(&config)?;
            let downloads = config.analytics.geoip_download.is_some();
            let db = open(&config).await?;
            let lock = sqlite_lock(&config.database)?;
            let address = SocketAddr::new(config.server.bind_host, config.server.port);
            let ready = Ready {
                db,
                config: Arc::new(config),
                geo: Arc::new(hywarp_http::GeoIp::new(geo, downloads)),
            };
            let runtime = Runtime::system();
            hywarp_http::update_geoip(&ready, &runtime);
            (App::ready(ready, runtime), address, lock)
        }
        None => {
            let (address, url, secret) = setup_access(site.env)?;
            // The banner is best effort: a lost line must not stop the server.
            let _ = out
                .write_all(setup_banner(&url, &secret).as_bytes())
                .and_then(|()| out.flush());
            let home = site.paths.home().to_path_buf();
            (
                App::setup(home, site.env.clone(), secret, Runtime::system()),
                address,
                None,
            )
        }
    };
    let bound = bind(address)
        .await
        .map_err(failed(format!("Cannot listen on {address}")));
    let (listener, mut signals) = bound.and_then(|listener| {
        hywarp_service::listen()
            .map(|signals| (listener, signals))
            .map_err(service_error)
    })?;
    let (version, pid) = (env!("CARGO_PKG_VERSION"), std::process::id());
    tracing::info!(version, pid, %address, "listening");
    // The pid only now: `service start` reports a server that listens and
    // has logged so, and `service stop` never signals one whose signal
    // handlers are not in place yet.
    lock.announce().map_err(service_error)?;
    app.read_public_folder().await;
    tokio::spawn(sweep(app.clone()));
    let paths = site.paths.clone();
    let shutdown = async move {
        let reason = signals.wait(&paths).await.to_string();
        tracing::info!(reason, "stopping");
    };
    let served = hywarp_http::serve(listener, app, shutdown)
        .await
        .map_err(failed("The server failed".into()));
    tracing::info!("stopped");
    served
}

/// Removes expired sessions, the click rows of detailed analytics past
/// their retention and the identifiers in them past theirs (ADR 0022), and
/// the audit events and their addresses past theirs (ADR 0028), now and
/// every [`SWEEP_EVERY`].
async fn sweep(app: App) {
    let mut every = tokio::time::interval(SWEEP_EVERY);
    loop {
        every.tick().await;
        // Setup mode has nothing to sweep.
        let removed = app.sweep().await.unwrap_or(0);
        tracing::debug!(removed, "expired sessions removed");
        let (removed, blanked) = app.sweep_visits().await.unwrap_or((0, 0));
        tracing::debug!(removed, blanked, "old click rows removed or blanked");
        let (removed, cleared) = app.sweep_audit().await.unwrap_or((0, 0));
        tracing::debug!(removed, cleared, "old audit events removed or cleared");
    }
}

fn service(command: ServiceCommand, site: &Site<'_>, out: &mut dyn Write) -> Result<Reply, String> {
    let paths = &site.paths;
    let error = service_error;
    match command {
        ServiceCommand::Start => start_service(site).map(Reply::text),
        ServiceCommand::Stop => stop_service(paths).map(Reply::text),
        ServiceCommand::Restart => {
            refuse_root(site.euid)?;
            let stopped = stop_service(paths)?;
            start_service(site).map(|started| Reply::text(stopped + &started))
        }
        ServiceCommand::Status => {
            let status = hywarp_service::status(paths).map_err(error)?;
            let last = hywarp_service::tail(&paths.log_file(), 1).map_err(error)?;
            let mut text = format!("{status}\n");
            for line in last {
                text.push_str("last log line: ");
                text.push_str(&line);
                text.push('\n');
            }
            let code = if status == Status::Stopped {
                EXIT_NOT_RUNNING
            } else {
                0
            };
            Ok(Reply { text, code })
        }
        ServiceCommand::Log {
            lines,
            follow: true,
        } => hywarp_service::follow(paths, lines, out, hywarp_service::POLL)
            .map(|()| Reply::text(String::new()))
            .map_err(error),
        ServiceCommand::Log { lines, .. } => {
            let mut text = String::new();
            for line in hywarp_service::tail(&paths.log_file(), lines).map_err(error)? {
                text.push_str(&line);
                text.push('\n');
            }
            Ok(Reply::text(text))
        }
    }
}

fn start_service(site: &Site<'_>) -> Result<String, String> {
    refuse_root(site.euid)?;
    let config = hywarp_config::load(site.paths.home(), site.env).map_err(config_error)?;
    let mut env: Vec<(String, String)> = site
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let mut banner = String::new();
    if config.is_none() {
        let (_, url, secret) = setup_access(site.env)?;
        banner = setup_banner(&url, &secret);
        env.push((SETUP_SECRET_ENV.into(), secret));
    }
    let spawn = Spawn {
        program: site.server.0.clone(),
        args: site.server.1.clone(),
        env,
    };
    let started =
        hywarp_service::start(&site.paths, &spawn, START_TIMEOUT).map_err(service_error)?;
    let mut text = format!("{started}\nlogs: {}\n", site.paths.log_file().display());
    // A server that was already running has its own secret.
    if let Started::Now(_) = started {
        text.push_str(&banner);
    }
    Ok(text)
}

fn stop_service(paths: &Paths) -> Result<String, String> {
    hywarp_service::stop(paths, STOP_GRACE)
        .map(|stopped| format!("{stopped}\n"))
        .map_err(service_error)
}

/// `hywarp migrate`.
async fn migrate(site: &Site<'_>) -> Result<String, String> {
    let config = server_config(site)?;
    let db = open(&config).await?;
    db.close().await;
    Ok(format!(
        "Database {} is up to date.\n",
        config.database.masked()
    ))
}

/// Questions and answers in the terminal.
struct Term<'a> {
    input: &'a mut dyn Input,
    out: &'a mut dyn Write,
    /// The first failed write, reported at the next answer: a question
    /// nobody saw must not be answered.
    broken: Option<String>,
}

impl<'a> Term<'a> {
    fn new(input: &'a mut dyn Input, out: &'a mut dyn Write) -> Term<'a> {
        Term {
            input,
            out,
            broken: None,
        }
    }

    fn say(&mut self, text: &str) {
        let written = self
            .out
            .write_all(text.as_bytes())
            .and_then(|()| self.out.flush());
        let error = written
            .err()
            .map(failed("Cannot write to the terminal".into()));
        self.broken = self.broken.take().or(error);
    }

    fn answer(&mut self, read: io::Result<String>) -> Result<String, String> {
        match self.broken.take() {
            Some(err) => Err(err),
            None => read.map_err(failed("Cannot read the answer".into())),
        }
    }

    /// Asks for a line; an empty answer takes `default`.
    fn ask(&mut self, label: &str, default: &str) -> Result<String, String> {
        let prompt = if default.is_empty() {
            format!("{label}: ")
        } else {
            format!("{label} [{default}]: ")
        };
        self.say(&prompt);
        let read = self.input.line();
        self.answer(read).map(|answer| {
            let answer = answer.trim();
            if answer.is_empty() { default } else { answer }.to_string()
        })
    }

    fn secret(&mut self, label: &str) -> Result<String, String> {
        self.say(&format!("{label}: "));
        let read = self.input.secret();
        self.answer(read)
    }

    fn yes(&mut self, label: &str, default: bool) -> Result<bool, String> {
        self.ask(label, if default { "yes" } else { "no" })
            .map(|answer| matches!(answer.to_ascii_lowercase().as_str(), "y" | "yes"))
    }

    fn errors(&mut self, errors: &FieldErrors) {
        let mut text = String::new();
        for (field, message) in errors {
            text.push_str(&format!("  {field}: {message}\n"));
        }
        self.say(&text);
    }
}

/// The URL the wizard suggests for a bind address and port.
fn suggested_url(bind: &str, port: &str) -> String {
    let host = bind.parse().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    let port = hywarp_config::parse_port(port).unwrap_or(hywarp_config::DEFAULT_PORT);
    hywarp_config::default_public_url(host, port)
}

/// `hywarp setup`: the browser wizard's steps, in the terminal.
async fn setup_wizard(site: &Site<'_>, term: &mut Term<'_>) -> Result<String, String> {
    refuse_root(site.euid)?;
    let home = site.paths.home();
    if hywarp_config::load(home, site.env)
        .map_err(config_error)?
        .is_some()
    {
        return Err(format!(
            "{} is already set up. Edit its .env to change the configuration.",
            home.display()
        ));
    }
    term.say("HyWarp setup. Press Enter to accept the value in brackets.\n\n");
    let server = loop {
        let bind = term.ask("Address to listen on", "127.0.0.1")?;
        let port = term.ask("Port", "8080")?;
        let url = term.ask("Public URL", &suggested_url(&bind, &port))?;
        let proxy = term.yes("Behind a reverse proxy?", false)?;
        match hywarp_setup::check_server(&url, &bind, port.parse().unwrap_or(0), proxy) {
            Ok(server) => break server,
            Err(errors) => term.errors(&errors),
        }
    };
    let database = loop {
        let kind = term.ask(
            &format!("Database ({})", hywarp_setup::DATABASE_KINDS),
            "sqlite",
        )?;
        let target = if kind == "sqlite" {
            term.ask("SQLite file", DEFAULT_SQLITE)?
        } else {
            term.secret("Database URL (hidden)")?
        };
        match hywarp_setup::check_database(kind.as_str(), &target, home).await {
            Ok(database) => break database,
            Err(errors) => term.errors(&errors),
        }
    };
    let admin = loop {
        let name = term.ask("Your name", "")?;
        let email = term.ask("Your email", "")?;
        let password = term.secret("Password (hidden, at least 12 characters)")?;
        let again = term.secret("Password again")?;
        let checked = if password == again {
            hywarp_setup::check_admin(&name, &email, &password)
        } else {
            Err(FieldErrors::from([(
                "password",
                "The two passwords differ.".into(),
            )]))
        };
        match checked {
            Ok(admin) => break admin,
            Err(errors) => term.errors(&errors),
        }
    };
    let answers = Answers {
        server: Some(server),
        database: Some(database),
        admin: Some(admin),
    };
    let review = answers.review().map(|review| {
        format!(
            "\nPublic URL: {}\nListen: {}:{}{}\nDatabase: {}\nAdmin: {}\n\n",
            review.public_url,
            review.bind_host,
            review.port,
            if review.behind_proxy {
                " behind a proxy"
            } else {
                ""
            },
            review.database,
            review.admin_email,
        )
    });
    term.say(&review.unwrap_or_default());
    if !term.yes("Install now?", true)? {
        return Err("Setup cancelled. Nothing was written.".into());
    }
    let now = hywarp_http::system_clock()();
    let installed = hywarp_setup::install(home, site.env, &answers, now)
        .await
        .map_err(|err| format!("Setup failed. {err}"))?;
    installed.db.close().await;
    let joined = if installed.joined {
        "\nThis database was set up already, so no admin was created: sign in with \
         its admin account."
    } else {
        ""
    };
    Ok(format!(
        "{joined}\nSetup complete. Start the server with `hywarp start` or `hywarp service start`, \
         then open {}\n",
        installed.config.server.public_url.as_str()
    ))
}

/// `hywarp admin reset-password`.
async fn reset_password(
    site: &Site<'_>,
    term: &mut Term<'_>,
    email: &str,
    disable_totp: bool,
) -> Result<String, String> {
    let config = server_config(site)?;
    let db = open(&config).await?;
    let outcome = reset(&db, term, email, disable_totp).await;
    db.close().await;
    outcome
}

async fn reset(
    db: &Db,
    term: &mut Term<'_>,
    email: &str,
    disable_totp: bool,
) -> Result<String, String> {
    let email = email.trim().to_lowercase();
    let found = db
        .credentials_by_email(&email)
        .await
        .map_err(|err| format!("Cannot read the account: {err}."))?;
    let user = found
        .ok_or_else(|| format!("No account has the email {email}."))?
        .user;
    let password = term.secret("New password (hidden)")?;
    let again = term.secret("New password again")?;
    if password != again {
        return Err("The two passwords differ. Nothing was changed.".into());
    }
    let hash = hywarp_auth::check_password_policy(&password)
        .map_err(|err| format!("The new password is not accepted. {err}"))
        .and_then(|()| hywarp_auth::hash_password(&password).map_err(crypto_error))?;
    // From the command line: no signed-in user made the change.
    let change = hywarp_db::Change {
        at: hywarp_http::system_clock()(),
        by: None,
    };
    let changed = async {
        db.set_password(user.id, &hash, &change).await?;
        if disable_totp {
            db.set_totp(user.id, None, false, &change).await?;
        }
        db.delete_user_sessions(user.id, None).await
    };
    let ended = changed
        .await
        .map_err(|err| format!("Cannot reset the password: {err}."))?;
    let event = hywarp_db::NewEvent {
        at: change.at,
        actor: None,
        token: None,
        action: "password.reset",
        target: Some(&email),
        ip: None,
        workspace_id: None,
        detail: None,
    };
    if let Err(err) = db.record_event(&event).await {
        tracing::warn!(%err, "audit event not recorded");
    }
    let totp = if disable_totp {
        " Two-factor sign-in is off."
    } else {
        ""
    };
    Ok(format!(
        "Password changed for {email}. Sessions ended: {ended}.{totp}\n"
    ))
}

/// The two ways the click rows may hold `address`: as it is written, and
/// as a socket that takes both IP versions writes an IPv4 address
/// (`::ffff:203.0.113.5`). An IPv6 address of no IPv4 one has one way, given
/// twice.
fn stored_forms(address: IpAddr) -> [String; 2] {
    let other = match address {
        IpAddr::V4(v4) => IpAddr::V6(v4.to_ipv6_mapped()),
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(address, IpAddr::V4),
    };
    [address.to_string(), other.to_string()]
}

/// `hywarp admin erase-visitor`.
async fn erase_visitor(site: &Site<'_>, address: &str) -> Result<String, String> {
    let config = server_config(site)?;
    let address: IpAddr = address.trim().parse().map_err(|_| {
        "That is not an IP address. Write it like 203.0.113.5 or 2001:db8::1.".to_string()
    })?;
    let db = open(&config).await?;
    let outcome = erase(&db, address, config.analytics.identifier_days).await;
    db.close().await;
    outcome
}

/// Erases the click rows of `address`. Rows older than `identifier_days`
/// have no address left to be found by, and the answer says so.
async fn erase(db: &Db, address: IpAddr, identifier_days: u32) -> Result<String, String> {
    let [given, other] = stored_forms(address);
    let erased = db
        .delete_visits_from(&given, &other)
        .await
        .map_err(|err| format!("Cannot erase the click rows: {err}."))?;
    // The count only: an event naming the address would keep what was
    // asked to be erased.
    let target = format!("click rows: {erased}");
    let event = hywarp_db::NewEvent {
        at: hywarp_http::system_clock()(),
        actor: None,
        action: "visitor.erased",
        target: Some(&target),
        ip: None,
        workspace_id: None,
        detail: None,
        token: None,
    };
    if let Err(err) = db.record_event(&event).await {
        tracing::warn!(%err, "audit event not recorded");
    }
    Ok(format!(
        "Click rows erased: {erased}. The daily click counts stay as they are. \
         Clicks older than {} keep no address, so none of them can be found by one.\n",
        period(identifier_days)
    ))
}

#[cfg(test)]
mod tests;
