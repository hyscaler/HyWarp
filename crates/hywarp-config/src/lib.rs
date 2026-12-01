// SPDX-License-Identifier: AGPL-3.0-or-later

//! Configuration (ADR 0003).
//!
//! Settings come from `.env` in the binary's folder, and real environment
//! variables always win over it. No `.env` and no `DATABASE_URL` in the
//! environment means the application is not set up yet, and the binary
//! starts in setup mode.

use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The file name looked up next to the binary.
pub const ENV_FILE: &str = ".env";

/// Default `PORT`.
pub const DEFAULT_PORT: u16 = 8080;

/// Default `SESSION_TTL_HOURS`: one week.
pub const DEFAULT_SESSION_TTL_HOURS: u64 = 168;
/// Default `SESSION_MAX_DAYS`: how long a sign-in lasts at most, in use or
/// not.
pub const DEFAULT_SESSION_MAX_DAYS: u64 = 30;

/// Default `LINK_CREATE_PER_HOUR`.
pub const DEFAULT_LINK_CREATE_PER_HOUR: usize = 120;
/// Largest `LINK_CREATE_PER_HOUR`.
pub const MAX_LINK_CREATE_PER_HOUR: usize = 1_000_000;

/// Default `ANALYTICS_RETENTION_DAYS`.
pub const DEFAULT_ANALYTICS_RETENTION_DAYS: u32 = 90;
/// Largest `ANALYTICS_RETENTION_DAYS`: ten years.
pub const MAX_ANALYTICS_RETENTION_DAYS: u32 = 3650;
/// Default `ANALYTICS_IDENTIFIER_DAYS`, or the retention when that is
/// shorter.
pub const DEFAULT_ANALYTICS_IDENTIFIER_DAYS: u32 = 30;

/// Default `AUDIT_RETENTION_DAYS`: a year.
pub const DEFAULT_AUDIT_RETENTION_DAYS: u32 = 365;
/// Shortest `AUDIT_RETENTION_DAYS`.
pub const MIN_AUDIT_RETENTION_DAYS: u32 = 30;
/// Largest `AUDIT_RETENTION_DAYS`: ten years.
pub const MAX_AUDIT_RETENTION_DAYS: u32 = 3650;
/// Default `AUDIT_IP_RETENTION_DAYS`, or the audit retention when that is
/// shorter.
pub const DEFAULT_AUDIT_IP_RETENTION_DAYS: u32 = 90;

/// A value that must never be printed or logged.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wraps a secret value.
    pub fn new(value: impl Into<String>) -> Secret {
        Secret(value.into())
    }

    /// The secret itself, for the code that needs it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

/// The database engines the application runs on (ADR 0004).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseKind {
    /// PostgreSQL, for production installations.
    Postgres,
    /// SQLite, a file in the installation folder; no server needed.
    Sqlite,
}

/// The `DATABASE_URL` schemes this build accepts, for error messages.
pub const SCHEMES: &str = concat!("postgres://, postgresql:// or ", "sqlite://");

/// Where the database is, as a validated `DATABASE_URL`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Database {
    kind: DatabaseKind,
    url: Secret,
}

impl Database {
    /// Parses a `DATABASE_URL`. A relative SQLite path is resolved against
    /// `home`, the installation folder, so the database never depends on the
    /// working directory.
    pub fn parse(url: &str, home: &Path) -> Result<Database, String> {
        if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            return Database::server(DatabaseKind::Postgres, url);
        }
        if let Some(path) = url.strip_prefix("sqlite://") {
            let path = path.split_once('?').map_or(path, |(path, _)| path);
            return Database::sqlite(Path::new(path), home);
        }
        Err(format!("must start with {SCHEMES}"))
    }

    /// A database server's URL, which must name a host.
    fn server(kind: DatabaseKind, url: &str) -> Result<Database, String> {
        let (_, rest) = url.split_once("://").unwrap_or_default();
        if rest.is_empty() || rest.starts_with('/') {
            return Err("has no host".into());
        }
        Ok(Database {
            kind,
            url: Secret::new(url),
        })
    }

    /// A SQLite database at `path`, relative to `home` unless absolute.
    pub fn sqlite(path: &Path, home: &Path) -> Result<Database, String> {
        if path.as_os_str().is_empty() {
            return Err("has no file path".into());
        }
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            home.join(path)
        };
        Ok(Database {
            kind: DatabaseKind::Sqlite,
            url: Secret::new(format!("sqlite://{}", path.display())),
        })
    }

    /// The engine.
    pub fn kind(&self) -> DatabaseKind {
        self.kind
    }

    /// The full URL, with any password. Only for opening connections.
    pub fn url(&self) -> &Secret {
        &self.url
    }

    /// The URL with any password replaced by `***`, safe to show.
    /// Everything up to the last `@` counts as credentials, so a password
    /// typed with a raw `/`, `?` or `#` is hidden too.
    pub fn masked(&self) -> String {
        let url = self.url.expose();
        let Some((scheme, rest)) = url.split_once("://") else {
            return url.to_string();
        };
        match rest
            .rsplit_once('@')
            .and_then(|(userinfo, host)| Some((userinfo.split_once(':')?.0, host)))
        {
            Some((user, host)) => format!("{scheme}://{user}:***@{host}"),
            None => url.to_string(),
        }
    }
}

/// A validated `PUBLIC_URL`: `http` or `https`, a host, an optional port,
/// nothing else. Stored without a trailing slash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicUrl(String);

impl PublicUrl {
    /// Checks `url`.
    pub fn parse(url: &str) -> Result<PublicUrl, String> {
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .ok_or("must start with http:// or https://")?;
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let trimmed = url.strip_suffix('/').unwrap_or(url);
        if rest.is_empty() {
            return Err("has no host".into());
        }
        let allowed =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']');
        if !rest.chars().all(allowed) {
            return Err("must be a scheme, a host and an optional port, with no path".into());
        }
        Ok(PublicUrl(trimmed.to_string()))
    }

    /// The URL, without a trailing slash.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The host, without scheme, port or brackets, as written (compare it
    /// without regard to case).
    pub fn host(&self) -> &str {
        let rest = self
            .0
            .split_once("://")
            .map_or(self.0.as_str(), |(_, rest)| rest);
        match rest.strip_prefix('[') {
            Some(v6) => v6.split(']').next().unwrap_or_default(),
            None => rest.split(':').next().unwrap_or_default(),
        }
        .trim_end_matches('.')
    }

    /// Whether browsers reach the application over HTTPS, so cookies get
    /// `Secure` and responses get HSTS.
    pub fn is_https(&self) -> bool {
        self.0.starts_with("https://")
    }
}

/// HTTP listener settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    /// `BIND_HOST`, default `127.0.0.1` so nothing is exposed by accident.
    pub bind_host: IpAddr,
    /// `PORT`, default 8080.
    pub port: u16,
    /// `BEHIND_PROXY`: trust `X-Forwarded-For`. Default false.
    pub behind_proxy: bool,
    /// `PUBLIC_URL`: the address users type. Default
    /// `http://<BIND_HOST>:<PORT>`.
    pub public_url: PublicUrl,
    /// `SHORT_URL`: a separate address for short links (ADR 0014). Its host
    /// differs from `PUBLIC_URL`'s. Unset: short links live at `PUBLIC_URL`.
    pub short_url: Option<PublicUrl>,
}

impl Server {
    /// Where short links are addressed: `SHORT_URL`, else `PUBLIC_URL`.
    pub fn link_base(&self) -> &str {
        self.short_url.as_ref().unwrap_or(&self.public_url).as_str()
    }
}

/// How log lines are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogFormat {
    /// One JSON object per line, the default.
    Json,
    /// Human readable lines.
    Text,
}

/// The complete configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// `DATABASE_URL`.
    pub database: Database,
    /// HTTP listener.
    pub server: Server,
    /// `LOG_FORMAT`: `json` (default) or `text`.
    pub log_format: LogFormat,
    /// `LOG_LEVEL`: a tracing filter, default `info`.
    pub log_level: String,
    /// `SESSION_TTL_HOURS`: how long a login lasts without use.
    pub session_ttl: Duration,
    /// `SESSION_MAX_DAYS`: how long a login lasts at most, however used.
    pub session_max: Duration,
    /// `OIDC_*`: single sign-on with an OpenID Connect provider; without
    /// them it is off.
    pub sso: Option<Sso>,
    /// `SMTP_URL` and `SMTP_FROM`: where email goes out; without them the
    /// email features are off.
    pub mail: Option<Mail>,
    /// `METRICS_TOKEN`: the bearer token `/metrics` wants; without it,
    /// `/metrics` is off.
    pub metrics_token: Option<Secret>,
    /// `LINK_CREATE_PER_HOUR`: how many links one user may create in an
    /// hour, by session or API token together. Default 120.
    pub link_create_per_hour: usize,
    /// `CAPTCHA_*`: a challenge on the public forms (ADR 0020); without
    /// them it is off and the server calls no CAPTCHA service.
    pub captcha: Option<Captcha>,
    /// `ANALYTICS_*` and `GEOIP_*`: what is kept of each click (ADR 0022).
    pub analytics: Analytics,
    /// `PUBLIC_DIR`, `PUBLIC_SCRIPTS` and `PRIVACY_URL`: the installation's
    /// own pages (ADR 0027).
    pub pages: Pages,
    /// `AUDIT_RETENTION_DAYS` and `AUDIT_IP_RETENTION_DAYS`: how long the
    /// audit log keeps its events and their addresses (ADR 0028).
    pub audit: Audit,
}

/// How long the audit log keeps what it records (ADR 0028).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Audit {
    /// `AUDIT_RETENTION_DAYS`: events older than this are deleted
    /// (default 365, 30 to 3650).
    pub retention_days: u32,
    /// `AUDIT_IP_RETENTION_DAYS`: the address of an event older than this
    /// is cleared and the event kept (default 90, at most
    /// `retention_days`).
    pub ip_days: u32,
}

/// Reads `AUDIT_RETENTION_DAYS` and `AUDIT_IP_RETENTION_DAYS`.
fn audit<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Result<Audit, ConfigError> {
    let retention_days = days(
        &get,
        "AUDIT_RETENTION_DAYS",
        MIN_AUDIT_RETENTION_DAYS..=MAX_AUDIT_RETENTION_DAYS,
        DEFAULT_AUDIT_RETENTION_DAYS,
    )?;
    let ip_days = days(
        &get,
        "AUDIT_IP_RETENTION_DAYS",
        1..=retention_days,
        DEFAULT_AUDIT_IP_RETENTION_DAYS.min(retention_days),
    )?;
    Ok(Audit {
        retention_days,
        ip_days,
    })
}

/// A number of days `key` sets within `range`, or `default` when unset.
fn days<'a>(
    get: impl Fn(&str) -> Option<&'a str>,
    key: &'static str,
    range: std::ops::RangeInclusive<u32>,
    default: u32,
) -> Result<u32, ConfigError> {
    get(key).map_or(Ok(default), |value| {
        value
            .parse::<u32>()
            .ok()
            .filter(|days| range.contains(days))
            .ok_or_else(|| ConfigError::Invalid {
                key,
                reason: format!("must be between {} and {}", range.start(), range.end()),
            })
    })
}

/// The installation's own pages (ADR 0027).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pages {
    /// `PUBLIC_DIR`: the folder whose files are served as they are,
    /// [`DEFAULT_PUBLIC_DIR`] in the installation folder unless set; a
    /// relative path starts at the installation folder. `None` when set
    /// empty, which turns the feature off. A folder that is not there
    /// serves nothing.
    pub public_dir: Option<PathBuf>,
    /// `PUBLIC_SCRIPTS`: whether those pages may run scripts of their own
    /// origin (default `false`: no script runs).
    pub scripts: bool,
    /// `PRIVACY_URL`: where the privacy policy is, a path on this server
    /// such as `/privacy` or an `https://` address. The dashboard, the
    /// sign-up page and the brief page link to it.
    pub privacy_url: Option<String>,
}

/// Default `PUBLIC_DIR`, in the installation folder.
pub const DEFAULT_PUBLIC_DIR: &str = "public";

/// Longest `PRIVACY_URL`, in bytes.
pub const PRIVACY_URL_MAX: usize = 2048;

/// Reads `PUBLIC_DIR`, `PUBLIC_SCRIPTS` and `PRIVACY_URL`. `public_dir` is
/// the value as set, empty included, which `get` leaves out.
fn pages<'a>(
    get: impl Fn(&str) -> Option<&'a str>,
    public_dir: Option<&str>,
    home: &Path,
) -> Result<Pages, ConfigError> {
    let invalid = |key: &'static str| move |reason: String| ConfigError::Invalid { key, reason };
    let public_dir = match public_dir.map(str::trim) {
        Some("") => None,
        Some(dir) => Some(home.join(dir)),
        None => Some(home.join(DEFAULT_PUBLIC_DIR)),
    };
    let scripts = parse_bool(get("PUBLIC_SCRIPTS")).map_err(invalid("PUBLIC_SCRIPTS"))?;
    let privacy_url = get("PRIVACY_URL")
        .map(parse_privacy_url)
        .transpose()
        .map_err(invalid("PRIVACY_URL"))?;
    Ok(Pages {
        public_dir,
        scripts,
        privacy_url,
    })
}

/// Parses `PRIVACY_URL`: a path on this server (`/privacy`) or an
/// `https://` address, at most [`PRIVACY_URL_MAX`] bytes of printable
/// ASCII with no quote, angle bracket or backslash, so it can go into a
/// page's link as it is.
pub fn parse_privacy_url(url: &str) -> Result<String, String> {
    let path = url.starts_with('/') && !url.starts_with("//");
    let https = url.len() > "https://".len() && url.starts_with("https://");
    let plain = url
        .chars()
        .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\'' | '<' | '>' | '\\' | '`'));
    if !(path || https) {
        Err("must be a path on this server such as /privacy, or an https:// address".into())
    } else if url.len() > PRIVACY_URL_MAX || !plain {
        Err(format!(
            "must be at most {PRIVACY_URL_MAX} characters, with no spaces, quotes, angle brackets or backslashes"
        ))
    } else {
        Ok(url.to_string())
    }
}

/// What is kept of each click (ADR 0022). Off by default: then only the
/// daily counters of ADR 0013 are written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analytics {
    /// `ANALYTICS_DETAILED`: keep a row per click with the visitor's
    /// address, user agent and screen size (default `false`).
    pub detailed: bool,
    /// `ANALYTICS_RETENTION_DAYS`: click rows older than this are deleted
    /// (default 90), also the rows kept before `detailed` was turned off.
    pub retention_days: u32,
    /// `ANALYTICS_IDENTIFIER_DAYS`: the address and user agent of a click
    /// row older than this are blanked and the row kept (default 30, at
    /// most `retention_days`).
    pub identifier_days: u32,
    /// `ANALYTICS_SCREEN`: who gets the brief page that reads the screen
    /// size.
    pub screen: ScreenRule,
    /// `ANALYTICS_HONOUR_GPC`: a click with `Sec-GPC: 1` or `DNT: 1` is
    /// counted and keeps no row (default `true`).
    pub honour_gpc: bool,
    /// `GEOIP_DATABASE`: an MMDB file that tells the country and city of an
    /// address; a relative path starts at the installation folder.
    pub geoip_database: Option<PathBuf>,
    /// Where the server keeps the GeoIP database it downloads and
    /// refreshes itself: `data/geoip` in the installation folder, with
    /// detailed analytics on, no `GEOIP_DATABASE` and `GEOIP_DOWNLOAD` not
    /// `false`. `None` when nothing is downloaded.
    pub geoip_download: Option<PathBuf>,
    /// `MAXMIND_ACCOUNT_ID` and `MAXMIND_LICENSE_KEY`: with them the
    /// database downloaded is MaxMind's GeoLite2 City, not DB-IP's.
    pub maxmind: Option<MaxMind>,
}

/// A MaxMind account the server downloads GeoLite2 City with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaxMind {
    /// `MAXMIND_ACCOUNT_ID`: digits only.
    pub account_id: String,
    /// `MAXMIND_LICENSE_KEY`.
    pub license_key: Secret,
}

/// Longest `MAXMIND_ACCOUNT_ID` and `MAXMIND_LICENSE_KEY`.
const MAXMIND_MAX: usize = 200;

/// Reads `MAXMIND_ACCOUNT_ID` and `MAXMIND_LICENSE_KEY`: both or neither.
/// No message repeats the key.
fn maxmind<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Result<Option<MaxMind>, ConfigError> {
    let invalid = |key: &'static str, reason: &str| ConfigError::Invalid {
        key,
        reason: reason.into(),
    };
    let (account_id, license_key) = match (get("MAXMIND_ACCOUNT_ID"), get("MAXMIND_LICENSE_KEY")) {
        (None, None) => return Ok(None),
        (Some(id), Some(key)) => (id, key),
        _ => {
            return Err(invalid(
                "MAXMIND_ACCOUNT_ID",
                "goes with MAXMIND_LICENSE_KEY, both or neither",
            ));
        }
    };
    if account_id.len() > MAXMIND_MAX || !account_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid(
            "MAXMIND_ACCOUNT_ID",
            "must be the account ID MaxMind shows: digits only",
        ));
    }
    if license_key.len() > MAXMIND_MAX || !license_key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(invalid(
            "MAXMIND_LICENSE_KEY",
            "must be a license key from MaxMind: at most 200 characters, without spaces",
        ));
    }
    Ok(Some(MaxMind {
        account_id: account_id.to_string(),
        license_key: Secret::new(license_key),
    }))
}

/// Who gets the brief page that reads the screen size (ADR 0022, amended
/// 2026-12-01). Reading it runs a script on the visitor's device, which
/// the ePrivacy Directive allows in Europe only with consent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenRule {
    /// `outside-europe`, the default: only visitors the GeoIP database
    /// places outside the EEA, the United Kingdom and Switzerland. An
    /// unknown place counts as Europe.
    OutsideEurope,
    /// `everywhere`: every browser, for an operator with a consent basis
    /// of their own.
    Everywhere,
    /// `never`: nobody.
    Never,
}

impl ScreenRule {
    /// The rule `ANALYTICS_SCREEN` names.
    pub fn parse(value: &str) -> Option<ScreenRule> {
        match value {
            "outside-europe" => Some(ScreenRule::OutsideEurope),
            "everywhere" => Some(ScreenRule::Everywhere),
            "never" => Some(ScreenRule::Never),
            _ => None,
        }
    }

    /// Its name in `ANALYTICS_SCREEN`.
    pub fn as_str(self) -> &'static str {
        match self {
            ScreenRule::OutsideEurope => "outside-europe",
            ScreenRule::Everywhere => "everywhere",
            ScreenRule::Never => "never",
        }
    }
}

/// The folder of the downloaded GeoIP database, in the installation
/// folder.
pub const GEOIP_DOWNLOAD_DIR: &str = "data/geoip";

/// Reads `ANALYTICS_DETAILED`, `ANALYTICS_RETENTION_DAYS`,
/// `GEOIP_DATABASE`, `GEOIP_DOWNLOAD` and the MaxMind account.
fn analytics<'a>(
    get: impl Fn(&str) -> Option<&'a str>,
    home: &Path,
) -> Result<Analytics, ConfigError> {
    let invalid = |key: &'static str, reason: String| ConfigError::Invalid { key, reason };
    let detailed = parse_bool(get("ANALYTICS_DETAILED"))
        .map_err(|reason| invalid("ANALYTICS_DETAILED", reason))?;
    let retention_days = match get("ANALYTICS_RETENTION_DAYS") {
        Some(days) => parse_retention_days(days)
            .map_err(|reason| invalid("ANALYTICS_RETENTION_DAYS", reason))?,
        None => DEFAULT_ANALYTICS_RETENTION_DAYS,
    };
    let geoip_database = get("GEOIP_DATABASE").map(|path| home.join(path));
    if geoip_database.is_some() && !detailed {
        return Err(invalid(
            "GEOIP_DATABASE",
            "needs ANALYTICS_DETAILED=true".into(),
        ));
    }
    // Downloading is on unless turned off; an unset value is not `false`.
    let download = match get("GEOIP_DOWNLOAD") {
        Some(value) => {
            parse_bool(Some(value)).map_err(|reason| invalid("GEOIP_DOWNLOAD", reason))?
        }
        None => true,
    };
    let maxmind = maxmind(&get)?;
    if maxmind.is_some() && !detailed {
        return Err(invalid(
            "MAXMIND_ACCOUNT_ID",
            "needs ANALYTICS_DETAILED=true".into(),
        ));
    }
    let geoip_download =
        (detailed && download && geoip_database.is_none()).then(|| home.join(GEOIP_DOWNLOAD_DIR));
    let identifier_days = days(
        &get,
        "ANALYTICS_IDENTIFIER_DAYS",
        1..=retention_days,
        DEFAULT_ANALYTICS_IDENTIFIER_DAYS.min(retention_days),
    )?;
    let screen = match get("ANALYTICS_SCREEN") {
        Some(value) => ScreenRule::parse(value).ok_or_else(|| {
            invalid(
                "ANALYTICS_SCREEN",
                "must be outside-europe, everywhere or never".into(),
            )
        })?,
        None => ScreenRule::OutsideEurope,
    };
    // Honoured unless turned off; an unset value is not `false`.
    let honour_gpc = match get("ANALYTICS_HONOUR_GPC") {
        Some(value) => {
            parse_bool(Some(value)).map_err(|reason| invalid("ANALYTICS_HONOUR_GPC", reason))?
        }
        None => true,
    };
    Ok(Analytics {
        detailed,
        retention_days,
        identifier_days,
        screen,
        honour_gpc,
        geoip_database,
        geoip_download,
        maxmind,
    })
}

/// Single sign-on with an OpenID Connect provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sso {
    /// `OIDC_ISSUER`: the provider's issuer URL, without a trailing slash.
    pub issuer: String,
    /// `OIDC_CLIENT_ID`.
    pub client_id: String,
    /// `OIDC_CLIENT_SECRET`.
    pub client_secret: Secret,
    /// `OIDC_NAME`: what the sign-in button says (default `Single sign-on`).
    pub name: String,
    /// `OIDC_CREATE_USERS`: whether a first sign-in creates a member
    /// account (default `false`: only existing accounts sign in).
    pub create_users: bool,
}

/// Reads the `OIDC_*` settings: issuer, client ID and secret all three,
/// or none.
fn sso<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Result<Option<Sso>, ConfigError> {
    let (issuer, client_id, secret) = match (
        get("OIDC_ISSUER"),
        get("OIDC_CLIENT_ID"),
        get("OIDC_CLIENT_SECRET"),
    ) {
        (None, None, None) => return Ok(None),
        (Some(issuer), Some(id), Some(secret)) => (issuer, id, secret),
        _ => {
            return Err(ConfigError::Invalid {
                key: "OIDC_ISSUER",
                reason: "goes with OIDC_CLIENT_ID and OIDC_CLIENT_SECRET, all three or none".into(),
            });
        }
    };
    let issuer = issuer.trim_end_matches('/');
    // HTTPS, except a provider on this machine (tests, development).
    let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
        .iter()
        .any(|prefix| issuer.starts_with(prefix));
    if !issuer.starts_with("https://") && !local {
        return Err(ConfigError::Invalid {
            key: "OIDC_ISSUER",
            reason: "must start with https://".into(),
        });
    }
    let create_users = match get("OIDC_CREATE_USERS") {
        None | Some("false") => false,
        Some("true") => true,
        Some(_) => {
            return Err(ConfigError::Invalid {
                key: "OIDC_CREATE_USERS",
                reason: "must be true or false".into(),
            });
        }
    };
    Ok(Some(Sso {
        issuer: issuer.to_string(),
        client_id: client_id.to_string(),
        client_secret: Secret::new(secret),
        name: get("OIDC_NAME").unwrap_or("Single sign-on").to_string(),
        create_users,
    }))
}

/// The CAPTCHA services the public forms can use (ADR 0020).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptchaProvider {
    /// Cloudflare Turnstile.
    Turnstile,
    /// hCaptcha.
    Hcaptcha,
    /// Google reCAPTCHA v2, the checkbox.
    Recaptcha,
}

/// What the Content Security Policy must allow for a provider's widget to
/// load and run, as each provider documents it. Nothing else is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptchaSources {
    /// `script-src`.
    pub script: &'static [&'static str],
    /// `frame-src`.
    pub frame: &'static [&'static str],
    /// `style-src`.
    pub style: &'static [&'static str],
    /// `connect-src`.
    pub connect: &'static [&'static str],
}

const HCAPTCHA_HOSTS: &[&str] = &["https://hcaptcha.com", "https://*.hcaptcha.com"];

impl CaptchaProvider {
    /// Every provider.
    pub const ALL: [CaptchaProvider; 3] = [
        CaptchaProvider::Turnstile,
        CaptchaProvider::Hcaptcha,
        CaptchaProvider::Recaptcha,
    ];

    /// The provider `CAPTCHA_PROVIDER` names.
    pub fn parse(name: &str) -> Option<CaptchaProvider> {
        CaptchaProvider::ALL
            .into_iter()
            .find(|provider| provider.as_str() == name)
    }

    /// The name in `CAPTCHA_PROVIDER` and in the API.
    pub fn as_str(self) -> &'static str {
        match self {
            CaptchaProvider::Turnstile => "turnstile",
            CaptchaProvider::Hcaptcha => "hcaptcha",
            CaptchaProvider::Recaptcha => "recaptcha",
        }
    }

    /// Where the server checks a token: a form `POST` of `secret`,
    /// `response` and optionally `remoteip`, answered in JSON.
    pub fn verify_url(self) -> &'static str {
        match self {
            CaptchaProvider::Turnstile => {
                "https://challenges.cloudflare.com/turnstile/v0/siteverify"
            }
            CaptchaProvider::Hcaptcha => "https://api.hcaptcha.com/siteverify",
            CaptchaProvider::Recaptcha => "https://www.google.com/recaptcha/api/siteverify",
        }
    }

    /// What the browser must be allowed to load for the widget.
    pub fn sources(self) -> CaptchaSources {
        match self {
            CaptchaProvider::Turnstile => CaptchaSources {
                script: &["https://challenges.cloudflare.com"],
                frame: &["https://challenges.cloudflare.com"],
                style: &[],
                connect: &[],
            },
            CaptchaProvider::Hcaptcha => CaptchaSources {
                script: HCAPTCHA_HOSTS,
                frame: HCAPTCHA_HOSTS,
                style: HCAPTCHA_HOSTS,
                connect: HCAPTCHA_HOSTS,
            },
            CaptchaProvider::Recaptcha => CaptchaSources {
                script: &[
                    "https://www.google.com/recaptcha/",
                    "https://www.gstatic.com/recaptcha/",
                ],
                frame: &[
                    "https://www.google.com/recaptcha/",
                    "https://recaptcha.google.com/recaptcha/",
                ],
                style: &[],
                connect: &["https://www.google.com/recaptcha/"],
            },
        }
    }
}

/// A CAPTCHA on the public forms (ADR 0020).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Captcha {
    /// `CAPTCHA_PROVIDER`: `turnstile`, `hcaptcha` or `recaptcha`.
    pub provider: CaptchaProvider,
    /// `CAPTCHA_SITE_KEY`: the public key the browser shows the widget
    /// with.
    pub site_key: String,
    /// `CAPTCHA_SECRET_KEY`: the key the server checks tokens with.
    pub secret_key: Secret,
    /// `CAPTCHA_SEND_CLIENT_IP`: whether the provider is also told the
    /// visitor's address when a token is checked (default `false`).
    pub send_client_ip: bool,
}

/// Longest `CAPTCHA_SITE_KEY`.
const MAX_CAPTCHA_SITE_KEY: usize = 200;

/// Reads the `CAPTCHA_*` settings: provider, site key and secret key all
/// three, or none.
fn captcha<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Result<Option<Captcha>, ConfigError> {
    let invalid = |key: &'static str, reason: &str| ConfigError::Invalid {
        key,
        reason: reason.into(),
    };
    let send_client_ip = get("CAPTCHA_SEND_CLIENT_IP");
    let (provider, site_key, secret_key) = match (
        get("CAPTCHA_PROVIDER"),
        get("CAPTCHA_SITE_KEY"),
        get("CAPTCHA_SECRET_KEY"),
    ) {
        (None, None, None) if send_client_ip.is_none() => return Ok(None),
        (None, None, None) => {
            return Err(invalid(
                "CAPTCHA_SEND_CLIENT_IP",
                "needs CAPTCHA_PROVIDER, CAPTCHA_SITE_KEY and CAPTCHA_SECRET_KEY",
            ));
        }
        (Some(provider), Some(site_key), Some(secret_key)) => (provider, site_key, secret_key),
        _ => {
            return Err(invalid(
                "CAPTCHA_PROVIDER",
                "goes with CAPTCHA_SITE_KEY and CAPTCHA_SECRET_KEY, all three or none",
            ));
        }
    };
    let provider = CaptchaProvider::parse(provider).ok_or_else(|| {
        invalid(
            "CAPTCHA_PROVIDER",
            "must be turnstile, hcaptcha or recaptcha",
        )
    })?;
    // The site key goes to every visitor and into the page: only what a
    // provider's key is made of.
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if site_key.len() > MAX_CAPTCHA_SITE_KEY || !site_key.chars().all(plain) {
        return Err(invalid(
            "CAPTCHA_SITE_KEY",
            "must be the provider's site key: letters, digits, '-', '_' and '.', at most 200 characters",
        ));
    }
    if secret_key.chars().any(char::is_whitespace) {
        return Err(invalid(
            "CAPTCHA_SECRET_KEY",
            "must be the provider's secret key, without spaces",
        ));
    }
    let send_client_ip =
        parse_bool(send_client_ip).map_err(|reason| invalid("CAPTCHA_SEND_CLIENT_IP", &reason))?;
    Ok(Some(Captcha {
        provider,
        site_key: site_key.to_string(),
        secret_key: Secret::new(secret_key),
        send_client_ip,
    }))
}

/// Where email goes out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mail {
    /// `SMTP_URL`: `smtps://user:password@host:465`, or `smtp://host:587?tls=required`
    /// (and `smtp://host:25` for a relay on the same machine).
    pub url: Secret,
    /// `SMTP_FROM`: the sender, such as `App <no-reply@example.com>`.
    pub from: String,
}

/// Why configuration could not be loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// A required key is not set.
    Missing(&'static str),
    /// A key has a value that cannot be used. Secret values are never
    /// included.
    Invalid {
        /// The key.
        key: &'static str,
        /// What is wrong.
        reason: String,
    },
    /// `.env` can be read by other users.
    InsecurePermissions {
        /// The file.
        path: PathBuf,
        /// Its permission bits.
        mode: u32,
    },
    /// `.env` could not be read, parsed or written.
    Io {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        message: String,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Missing(key) => write!(f, "{key} is not set."),
            ConfigError::Invalid { key, reason } => write!(f, "{key} {reason}."),
            ConfigError::InsecurePermissions { path, mode } => write!(
                f,
                "{} has mode {mode:o}. It holds secrets, so only its owner may read it (chmod 600).",
                path.display()
            ),
            ConfigError::Io { path, message } => write!(f, "{}: {message}.", path.display()),
        }
    }
}

impl std::error::Error for ConfigError {}

fn io_error(path: &Path) -> impl FnOnce(String) -> ConfigError + '_ {
    move |message| ConfigError::Io {
        path: path.to_path_buf(),
        message,
    }
}

/// Loads `.env` from `home` with `env` layered on top.
///
/// Returns `Ok(None)` when the application has not been set up yet.
pub fn load(home: &Path, env: &HashMap<String, String>) -> Result<Option<Config>, ConfigError> {
    let path = home.join(ENV_FILE);
    let mut values = read_env_file(&path)?.unwrap_or_default();
    values.extend(env.iter().map(|(k, v)| (k.clone(), v.clone())));
    if !values.contains_key("DATABASE_URL") {
        return Ok(None);
    }
    parse(&values, home).map(Some)
}

/// The keys and values in `.env`, or `None` when there is no such file.
fn read_env_file(path: &Path) -> Result<Option<HashMap<String, String>>, ConfigError> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(io_error(path)(err.to_string())),
    };
    check_private(path, &metadata)?;
    let iter = dotenvy::from_path_iter(path).map_err(|err| io_error(path)(err.to_string()))?;
    iter.map(|item| item.map_err(|err| io_error(path)(err.to_string())))
        .collect::<Result<HashMap<_, _>, _>>()
        .map(Some)
}

#[cfg(unix)]
fn check_private(path: &Path, metadata: &std::fs::Metadata) -> Result<(), ConfigError> {
    use std::os::unix::fs::PermissionsExt;
    let mode = metadata.permissions().mode() & 0o777;
    if mode & 0o077 == 0 {
        Ok(())
    } else {
        Err(ConfigError::InsecurePermissions {
            path: path.to_path_buf(),
            mode,
        })
    }
}

/// Windows has no mode bits; the folder's ACL protects `.env` there
/// (docs/DEPLOYMENT.md).
#[cfg(not(unix))]
fn check_private(_: &Path, _: &std::fs::Metadata) -> Result<(), ConfigError> {
    Ok(())
}

fn parse(values: &HashMap<String, String>, home: &Path) -> Result<Config, ConfigError> {
    let get = |key: &str| values.get(key).map(|v| v.trim()).filter(|v| !v.is_empty());
    let invalid = |key: &'static str| move |reason: String| ConfigError::Invalid { key, reason };
    let database = get("DATABASE_URL").ok_or(ConfigError::Missing("DATABASE_URL"))?;
    let database = Database::parse(database, home).map_err(invalid("DATABASE_URL"))?;
    let bind_host = match get("BIND_HOST") {
        Some(host) => host
            .parse()
            .map_err(|_| invalid("BIND_HOST")("must be an IP address".into()))?,
        None => IpAddr::from([127, 0, 0, 1]),
    };
    let port = match get("PORT") {
        Some(port) => parse_port(port).map_err(invalid("PORT"))?,
        None => DEFAULT_PORT,
    };
    let behind_proxy = parse_bool(get("BEHIND_PROXY")).map_err(invalid("BEHIND_PROXY"))?;
    let public_url = match get("PUBLIC_URL") {
        Some(url) => PublicUrl::parse(url).map_err(invalid("PUBLIC_URL"))?,
        None => PublicUrl(default_public_url(bind_host, port)),
    };
    let short_url = match get("SHORT_URL") {
        Some(url) => {
            let short = PublicUrl::parse(url).map_err(invalid("SHORT_URL"))?;
            if short.host().eq_ignore_ascii_case(public_url.host()) {
                return Err(invalid("SHORT_URL")(
                    "must have a different host than PUBLIC_URL (ports do not tell hosts apart)"
                        .into(),
                ));
            }
            Some(short)
        }
        None => None,
    };
    let log_format = match get("LOG_FORMAT") {
        None | Some("json") => LogFormat::Json,
        Some("text") => LogFormat::Text,
        Some(_) => return Err(invalid("LOG_FORMAT")("must be json or text".into())),
    };
    let ttl_hours = match get("SESSION_TTL_HOURS") {
        Some(hours) => hours
            .parse::<u64>()
            .ok()
            .filter(|h| (1..=8760).contains(h))
            .ok_or_else(|| invalid("SESSION_TTL_HOURS")("must be between 1 and 8760".into()))?,
        None => DEFAULT_SESSION_TTL_HOURS,
    };
    let max_days = match get("SESSION_MAX_DAYS") {
        Some(days) => days
            .parse::<u64>()
            .ok()
            .filter(|d| (1..=3650).contains(d))
            .ok_or_else(|| invalid("SESSION_MAX_DAYS")("must be between 1 and 3650".into()))?,
        None => DEFAULT_SESSION_MAX_DAYS,
    };
    let sso = sso(get)?;
    let mail = match (get("SMTP_URL"), get("SMTP_FROM")) {
        (None, None) => None,
        (Some(url), Some(from)) => {
            if !url.starts_with("smtp://") && !url.starts_with("smtps://") {
                return Err(invalid("SMTP_URL")(
                    "must start with smtp:// or smtps://".into(),
                ));
            }
            if !from.contains('@') {
                return Err(invalid("SMTP_FROM")(
                    "must be an email address, such as App <no-reply@example.com>".into(),
                ));
            }
            Some(Mail {
                url: Secret::new(url),
                from: from.to_string(),
            })
        }
        (Some(_), None) => return Err(invalid("SMTP_FROM")("is needed with SMTP_URL".into())),
        (None, Some(_)) => return Err(invalid("SMTP_URL")("is needed with SMTP_FROM".into())),
    };
    let metrics_token = match get("METRICS_TOKEN") {
        Some(token) if token.len() >= 32 => Some(Secret::new(token)),
        Some(_) => {
            return Err(invalid("METRICS_TOKEN")(
                "must be at least 32 characters".into(),
            ));
        }
        None => None,
    };
    let link_create_per_hour = match get("LINK_CREATE_PER_HOUR") {
        Some(limit) => limit
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=MAX_LINK_CREATE_PER_HOUR).contains(n))
            .ok_or_else(|| {
                invalid("LINK_CREATE_PER_HOUR")(format!(
                    "must be between 1 and {MAX_LINK_CREATE_PER_HOUR}"
                ))
            })?,
        None => DEFAULT_LINK_CREATE_PER_HOUR,
    };
    let captcha = captcha(get)?;
    let analytics = analytics(get, home)?;
    let pages = pages(get, values.get("PUBLIC_DIR").map(String::as_str), home)?;
    let audit = audit(get)?;
    Ok(Config {
        database,
        server: Server {
            bind_host,
            port,
            behind_proxy,
            public_url,
            short_url,
        },
        log_format,
        log_level: get("LOG_LEVEL").unwrap_or("info").to_string(),
        session_ttl: Duration::from_secs(ttl_hours * 3600),
        session_max: Duration::from_secs(max_days * 86_400),
        sso,
        mail,
        metrics_token,
        link_create_per_hour,
        captcha,
        analytics,
        pages,
        audit,
    })
}

/// Parses a TCP port, 1 to 65535.
pub fn parse_port(port: &str) -> Result<u16, String> {
    port.parse::<u16>()
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| "must be between 1 and 65535".into())
}

/// Parses `ANALYTICS_RETENTION_DAYS`, 1 to
/// [`MAX_ANALYTICS_RETENTION_DAYS`].
pub fn parse_retention_days(days: &str) -> Result<u32, String> {
    days.parse::<u32>()
        .ok()
        .filter(|days| (1..=MAX_ANALYTICS_RETENTION_DAYS).contains(days))
        .ok_or_else(|| format!("must be between 1 and {MAX_ANALYTICS_RETENTION_DAYS}"))
}

fn parse_bool(value: Option<&str>) -> Result<bool, String> {
    match value {
        None | Some("false" | "0" | "no" | "off") => Ok(false),
        Some("true" | "1" | "yes" | "on") => Ok(true),
        Some(_) => Err("must be true or false".into()),
    }
}

/// `http://<host>:<port>`, with IPv6 hosts in brackets and loopback for
/// an unspecified host.
pub fn default_public_url(host: IpAddr, port: u16) -> String {
    // Listening on every address: this machine is reachable on loopback.
    match host {
        IpAddr::V4(v4) if v4.is_unspecified() => format!("http://127.0.0.1:{port}"),
        IpAddr::V4(v4) => format!("http://{v4}:{port}"),
        IpAddr::V6(v6) if v6.is_unspecified() => format!("http://[::1]:{port}"),
        IpAddr::V6(v6) => format!("http://[{v6}]:{port}"),
    }
}

/// Writes `.env` in `home` with `entries`, readable by its owner only. The
/// file is written next to its final name and renamed into place, so a
/// failure never leaves a half-written configuration.
pub fn write_env(home: &Path, entries: &[(&'static str, String)]) -> Result<PathBuf, ConfigError> {
    let path = home.join(ENV_FILE);
    let tmp = home.join(".env.tmp");
    let mut text = String::from(
        "# Written by the setup wizard. Real environment variables override these values.\n",
    );
    for (key, value) in entries {
        if value.chars().any(char::is_control) {
            return Err(ConfigError::Invalid {
                key,
                reason: "must not contain control characters".into(),
            });
        }
        text.push_str(key);
        text.push('=');
        text.push_str(&quote(value));
        text.push('\n');
    }
    write_private(&tmp, text.as_bytes())
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|err| io_error(&path)(err.to_string()))?;
    Ok(path)
}

/// Quotes a value for `.env` when it has characters dotenv would otherwise
/// interpret. Single quotes stop `$` expansion; a single quote itself is
/// written as `'"'"'`, closing the quote around a double-quoted one, as in
/// a shell.
fn quote(value: &str) -> String {
    let plain = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./:@%+,=[]".contains(c));
    if plain {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\"'\"'"))
    }
}

/// Writes a file its owner alone can read. Windows has no mode: a new file
/// there inherits the folder's access list.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
}

#[cfg(test)]
mod tests;
