// SPDX-License-Identifier: AGPL-3.0-or-later

//! The HTTP server (docs/API.md): the JSON API under `/api/v1`, the setup
//! wizard's API while unconfigured, `/healthz` and `/readyz`, and for every
//! other path a short link's redirect or the embedded frontend.
//!
//! The server starts in one of two modes. In setup mode only the setup API,
//! health and the frontend answer; a successful install switches the same
//! running server into ready mode, without a restart.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::extract::{DefaultBodyLimit, FromRequest, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::delete;
use axum::routing::{get, patch, post};
use hywarp_config::Config;
use hywarp_db::{Db, Session, User};
use serde::de::DeserializeOwned;
use tokio::sync::{Mutex, RwLock, watch};

mod abuse;
mod analytics;
mod assets;
mod audit;
mod auth;
mod brief;
pub mod captcha;
mod click_queue;
pub mod cookies;
mod dashboard;
mod email;
mod error;
mod geo;
mod geo_archive;
mod geo_maxmind;
mod geo_update;
mod limiter;
mod links;
mod links_csv;
mod metrics;
mod organization_tokens;
mod organizations;
mod outbound;
mod phone;
mod public;
mod qr;
mod setup;
mod sso;
mod tags;
#[cfg(any(test, feature = "testkit"))]
pub mod testkit;
mod tokens;
mod users;

pub use brief::{SCREEN_REPORT_MAX, SCREEN_SIDE_MAX, SCREEN_TOKEN_LEN, parse_screen_report};
pub use error::ApiError;
pub use geo::{Geo, GeoIp, Place, SCREEN_CONSENT_COUNTRIES, screen_allowed_from};
pub use geo_archive::{GEOLITE2_CITY, geolite2_city_from_tar};
pub use geo_update::{GeoipUpdates, update_geoip};
use limiter::Limiter;

/// The application's display name, for TOTP labels.
pub const APP_NAME: &str = "HyWarp";

/// Largest accepted request body: the API only takes small JSON, except
/// the CSV of a link import, which has its own limit.
pub const BODY_LIMIT: usize = 64 * 1024;

/// A source of Unix seconds, replaceable in tests.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The system clock.
pub fn system_clock() -> Clock {
    Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
    })
}

/// Who must use two-factor sign-in. [`TOTP_POLICY`] is the project's
/// choice, set by `scripts/init-project.sh`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TotpPolicy {
    /// Everyone chooses for themselves.
    Optional,
    /// Admins must turn it on.
    Admins,
    /// Everyone must turn it on.
    Everyone,
}

/// This project's two-factor policy.
pub const TOTP_POLICY: TotpPolicy = TotpPolicy::Optional;

impl TotpPolicy {
    /// Whether the policy covers `user`, whatever their current setting.
    pub fn covers(self, user: &User) -> bool {
        match self {
            TotpPolicy::Optional => false,
            TotpPolicy::Admins => user.role == hywarp_db::Role::Admin,
            TotpPolicy::Everyone => true,
        }
    }

    /// Whether `user` must turn two-factor sign-in on before anything
    /// else.
    pub fn requires(self, user: &User) -> bool {
        self.covers(user) && !user.totp_enabled
    }
}

/// A source of random bytes, replaceable in tests.
pub type Random = Arc<dyn Fn(&mut [u8]) -> Result<(), hywarp_auth::CryptoError> + Send + Sync>;

/// What the application takes from the outside world besides its
/// configuration: the time, randomness and the project's policies.
#[derive(Clone)]
pub struct Runtime {
    /// Unix seconds.
    pub clock: Clock,
    /// Random bytes.
    pub random: Random,
    /// Who must use two-factor sign-in.
    pub totp_policy: TotpPolicy,
    /// Where CAPTCHA tokens are checked, in place of the configured
    /// provider's own address. Only tests set it, to a provider of their
    /// own; no setting reaches it.
    pub captcha_verify_url: Option<String>,
    /// Where and how often the GeoIP database is downloaded, when the
    /// server downloads its own. Only tests change it.
    pub geoip_updates: GeoipUpdates,
}

impl Runtime {
    /// The system clock and the operating system's random source.
    pub fn system() -> Runtime {
        Runtime {
            clock: system_clock(),
            random: Arc::new(hywarp_auth::fill_random),
            totp_policy: TOTP_POLICY,
            captcha_verify_url: None,
            geoip_updates: GeoipUpdates::standard(),
        }
    }
}

/// A configured, connected application.
#[derive(Clone, Debug)]
pub struct Ready {
    /// The database.
    pub db: Db,
    /// The configuration.
    pub config: Arc<Config>,
    /// The GeoIP database in use (ADR 0022): the one of `GEOIP_DATABASE`,
    /// opened when the server starts, or the one it downloads.
    pub geo: Arc<GeoIp>,
}

enum Mode {
    Setup(setup::Wizard),
    Ready(Ready),
}

struct Inner {
    mode: RwLock<Mode>,
    /// Wrong setup secrets per address. Setup mode has no database, and
    /// each server prints a secret of its own, so this one stays in memory;
    /// the other limits on unauthenticated routes are counted in the
    /// database (docs/adr/0024-several-instances.md).
    setup_limiter: Mutex<Limiter>,
    /// Link creations per user, within an hour.
    link_limiter: Mutex<Limiter>,
    /// Screen size reports per address, within a minute (ADR 0022).
    screen_limiter: Mutex<Limiter>,
    metrics: Arc<Mutex<metrics::Metrics>>,
    clicks: click_queue::Clicks,
    /// The blocked hosts, loaded on first use, dropped when an admin
    /// changes them here and checked against the database's version every
    /// few seconds for changes made on other servers
    /// (docs/adr/0016-abuse-controls.md, docs/adr/0024-several-instances.md).
    blocklist: RwLock<Option<abuse::Cached>>,
    /// The top-level entries of the public folder, read again every few
    /// seconds (docs/adr/0027-public-pages.md).
    public: RwLock<Option<public::Cached>>,
    started_at: i64,
    runtime: Runtime,
    installed: watch::Sender<Option<Ready>>,
}

/// The shared application state.
#[derive(Clone)]
pub struct App {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("App")
    }
}

impl App {
    fn new(mode: Mode, runtime: Runtime) -> App {
        let metrics = Arc::new(Mutex::new(metrics::Metrics::default()));
        App {
            inner: Arc::new(Inner {
                mode: RwLock::new(mode),
                setup_limiter: Mutex::new(Limiter::default()),
                link_limiter: Mutex::new(Limiter::new(3600)),
                screen_limiter: Mutex::new(Limiter::new(brief::SCREEN_WINDOW)),
                clicks: click_queue::Clicks::new(metrics.clone(), runtime.random.clone()),
                metrics,
                blocklist: RwLock::new(None),
                public: RwLock::new(None),
                started_at: (runtime.clock)(),
                runtime,
                installed: watch::channel(None).0,
            }),
        }
    }

    /// A configured application.
    pub fn ready(ready: Ready, runtime: Runtime) -> App {
        App::new(Mode::Ready(ready), runtime)
    }

    /// An unconfigured application in setup mode. `home` is where install
    /// writes `.env`, `env` the process environment it is loaded with, and
    /// `secret` the one-time access secret printed for the operator.
    pub fn setup(
        home: PathBuf,
        env: HashMap<String, String>,
        secret: String,
        runtime: Runtime,
    ) -> App {
        App::new(Mode::Setup(setup::Wizard::new(home, env, secret)), runtime)
    }

    /// Unix seconds now.
    pub fn now(&self) -> i64 {
        (self.inner.runtime.clock)()
    }

    /// `N` random bytes; `500` if the system has none.
    fn random<const N: usize>(&self) -> Result<[u8; N], ApiError> {
        let mut bytes = [0u8; N];
        (self.inner.runtime.random)(&mut bytes)
            .map(|()| bytes)
            .map_err(ApiError::internal)
    }

    /// A fresh cookie token and CSRF token.
    fn tokens(&self) -> Result<(String, String), ApiError> {
        self.random::<64>().map(|bytes| {
            let (token, csrf) = bytes.split_at(32);
            (
                hywarp_auth::encode_token(token),
                hywarp_auth::encode_token(csrf),
            )
        })
    }

    /// Hashes a password off the async runtime: Argon2 is deliberately
    /// slow.
    async fn hash(&self, password: String) -> Result<String, ApiError> {
        let salt = self.random::<16>()?;
        tokio::task::spawn_blocking(move || hywarp_auth::hash_password_with_salt(&password, &salt))
            .await
            .map_err(ApiError::internal)
            .and_then(|hashed| hashed.map_err(ApiError::internal))
    }

    /// Resolves with the configuration once the setup wizard installs.
    pub fn installed(&self) -> watch::Receiver<Option<Ready>> {
        self.inner.installed.subscribe()
    }

    /// The configured application, or `503` in setup mode.
    async fn ready_state(&self) -> Result<Ready, ApiError> {
        match &*self.inner.mode.read().await {
            Mode::Ready(ready) => Ok(ready.clone()),
            Mode::Setup(_) => Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "The application is not set up yet.",
            )),
        }
    }

    /// Removes expired sessions, the single sign-ons that ended and the
    /// rate limit attempts no window counts any more, and answers how many
    /// rows went; the binary calls this periodically. Every server of an
    /// installation runs it: each delete removes only what has ended, so
    /// running it twice at once removes nothing twice
    /// (docs/adr/0024-several-instances.md).
    pub async fn sweep(&self) -> Result<u64, ApiError> {
        let ready = self.ready_state().await?;
        let (db, now) = (&ready.db, self.now());
        let sessions = db.delete_expired_sessions(now).await?;
        let sign_ons = db.delete_expired_sso_pending(now).await?;
        let attempts = db
            .delete_rate_attempts_before(now - limiter::WINDOW)
            .await?;
        Ok(sessions + sign_ons + attempts)
    }

    /// Reads the public folder's top-level entries and logs what they hide
    /// (docs/adr/0027-public-pages.md); the binary calls this when it
    /// starts, so a conflict shows before the first request. Nothing in
    /// setup mode.
    pub async fn read_public_folder(&self) {
        if let Ok(ready) = self.ready_state().await {
            public::entries(self, &ready).await;
        }
    }

    /// Deletes the click rows of detailed analytics that are older than
    /// `ANALYTICS_RETENTION_DAYS`, blanks the address and user agent of
    /// those older than `ANALYTICS_IDENTIFIER_DAYS`, and deletes the
    /// secrets of visitor keys once the day after theirs is over (ADR
    /// 0022); how many rows were deleted and how many blanked. The binary
    /// calls this periodically. It runs with detailed analytics off too, so
    /// rows kept before they were turned off still reach their end.
    pub async fn sweep_visits(&self) -> Result<(u64, u64), ApiError> {
        let ready = self.ready_state().await?;
        let (db, now) = (&ready.db, self.now());
        let analytics = &ready.config.analytics;
        let deleted = db
            .delete_visits_before(now - days(analytics.retention_days))
            .await?;
        let blanked = db
            .blank_visit_identifiers_before(now - days(analytics.identifier_days))
            .await?;
        db.delete_visitor_salts_before(now.div_euclid(86_400) - 1)
            .await?;
        Ok((deleted, blanked))
    }

    /// Deletes the audit events older than `AUDIT_RETENTION_DAYS` and clears
    /// the address of those older than `AUDIT_IP_RETENTION_DAYS`
    /// (docs/adr/0028-audit-retention.md); how many were deleted and how
    /// many cleared. The binary calls this periodically.
    pub async fn sweep_audit(&self) -> Result<(u64, u64), ApiError> {
        let ready = self.ready_state().await?;
        let (db, now) = (&ready.db, self.now());
        let audit = &ready.config.audit;
        let deleted = db
            .delete_events_before(now - days(audit.retention_days))
            .await?;
        let cleared = db.clear_event_ips_before(now - days(audit.ip_days)).await?;
        Ok((deleted, cleared))
    }
}

/// `n` days in seconds.
fn days(n: u32) -> i64 {
    i64::from(n) * 86_400
}

/// The client address: the last `X-Forwarded-For` hop behind a proxy, the
/// socket's address otherwise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientIp(pub String);

impl ClientIp {
    fn from_parts(parts: &Parts, behind_proxy: bool) -> ClientIp {
        ClientIp::of(&parts.headers, &parts.extensions, behind_proxy)
    }

    /// The client address of a request with these headers and extensions.
    fn of(
        headers: &axum::http::HeaderMap,
        extensions: &axum::http::Extensions,
        behind_proxy: bool,
    ) -> ClientIp {
        let forwarded = behind_proxy
            .then(|| headers.get("x-forwarded-for"))
            .flatten()
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.rsplit(',').next())
            .map(|hop| hop.trim().to_string())
            .filter(|hop| !hop.is_empty());
        let socket = extensions
            .get::<axum::extract::ConnectInfo<SocketAddr>>()
            .map(|info| info.0.ip().to_string());
        ClientIp(forwarded.or(socket).unwrap_or_else(|| "unknown".into()))
    }
}

impl FromRequestParts<App> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<ClientIp, Self::Rejection> {
        // Setup mode has no proxy setting yet: the socket address counts.
        let behind_proxy = match &*app.inner.mode.read().await {
            Mode::Ready(ready) => ready.config.server.behind_proxy,
            Mode::Setup(_) => false,
        };
        Ok(ClientIp::from_parts(parts, behind_proxy))
    }
}

/// A signed-in user and their session, with CSRF checked for unsafe
/// methods.
#[derive(Clone, Debug)]
pub struct Authed {
    /// The user.
    pub user: User,
    /// Their session; `None` for a request with an API token.
    pub session: Option<Session>,
    /// The application.
    pub ready: Ready,
    /// The client address.
    pub ip: ClientIp,
    /// Unix seconds when the request came in.
    pub now: i64,
}

impl Authed {
    /// A change made now by this user (ADR 0009).
    pub fn change(&self) -> hywarp_db::Change {
        hywarp_db::Change {
            at: self.now,
            by: Some(self.user.id),
        }
    }
}

/// Who acts in a workspace: a user (with a session or a personal token),
/// or an organization token (docs/adr/0026-organization-tokens.md).
#[derive(Clone, Debug)]
pub enum Who {
    /// A signed-in user, with their role in each workspace.
    User(User),
    /// An organization token, with its role in its organization only.
    Token(hywarp_db::OrganizationToken),
}

/// Who acts on a request to the links, tags and statistics of a
/// workspace: the routes an organization token may reach. Every other
/// route takes [`Authed`], which refuses organization tokens.
#[derive(Clone, Debug)]
pub struct Actor {
    /// Who it is.
    pub who: Who,
    /// The application.
    pub ready: Ready,
    /// The client address.
    pub ip: ClientIp,
    /// Unix seconds when the request came in.
    pub now: i64,
}

impl From<Authed> for Actor {
    fn from(authed: Authed) -> Actor {
        Actor {
            who: Who::User(authed.user),
            ready: authed.ready,
            ip: authed.ip,
            now: authed.now,
        }
    }
}

impl Actor {
    /// What `created_by` and the other `*_by` columns hold for this
    /// actor: the user's ID, or the token's as [`hywarp_db::token_actor`].
    pub fn id(&self) -> i64 {
        match &self.who {
            Who::User(user) => user.id,
            Who::Token(token) => hywarp_db::token_actor(token.id),
        }
    }

    /// A change made now by this actor (ADR 0009).
    pub fn change(&self) -> hywarp_db::Change {
        hywarp_db::Change {
            at: self.now,
            by: Some(self.id()),
        }
    }

    /// The actor's role in a live workspace; `404` when a user is not a
    /// member, and for a token in every workspace but its own.
    pub(crate) async fn role_in(
        &self,
        workspace_id: i64,
    ) -> Result<hywarp_db::WorkspaceRole, ApiError> {
        match &self.who {
            Who::User(user) => self
                .ready
                .db
                .workspace_role(workspace_id, user.id)
                .await?
                .ok_or_else(ApiError::not_found),
            Who::Token(token) if token.workspace_id == workspace_id => Ok(token.role),
            Who::Token(_) => Err(ApiError::not_found()),
        }
    }
}

impl FromRequestParts<App> for Actor {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Actor, ApiError> {
        match tokens::bearer(parts).filter(|token| organization_tokens::is_one(token)) {
            Some(token) => organization_tokens::authenticate(app, parts, token).await,
            None => Authed::from_request_parts(parts, app)
                .await
                .map(Actor::from),
        }
    }
}

/// A user signed in with a session (never an API token), before the
/// policy's two-factor check, for the endpoints a user needs to turn it on:
/// the session, sign-out and TOTP setup.
#[derive(Clone, Debug)]
pub struct SignedIn(pub Authed, pub Session);

/// Whether a method changes state and so needs the CSRF token.
fn is_unsafe(method: &Method) -> bool {
    !matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn csrf_ok(parts: &Parts, expected: &str) -> bool {
    !is_unsafe(&parts.method)
        || parts
            .headers
            .get("x-csrf-token")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|sent| hywarp_auth::secrets_match(sent, expected))
}

impl FromRequestParts<App> for Authed {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Authed, ApiError> {
        let authed = match tokens::bearer(parts) {
            Some(token) if organization_tokens::is_one(token) => {
                return Err(organization_tokens::not_here());
            }
            Some(token) => tokens::authenticate(app, parts, token).await?,
            None => SignedIn::from_request_parts(parts, app).await?.0,
        };
        if app.inner.runtime.totp_policy.requires(&authed.user) {
            return Err(ApiError::forbidden(
                "Turn on two-factor sign-in to continue.",
            ));
        }
        Ok(authed)
    }
}

impl FromRequestParts<App> for SignedIn {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<SignedIn, ApiError> {
        let ready = app.ready_state().await?;
        let token =
            cookies::get(&parts.headers, cookies::SESSION).ok_or_else(ApiError::unauthorized)?;
        let now = app.now();
        let session = ready
            .db
            .session(&hywarp_auth::token_hash(token), now)
            .await?
            .filter(|session| !session.mfa_pending)
            .ok_or_else(ApiError::unauthorized)?;
        let user = ready
            .db
            .user(session.user_id)
            .await?
            .filter(|user| !user.disabled)
            .ok_or_else(ApiError::unauthorized)?;
        if !csrf_ok(parts, &session.csrf_token) {
            return Err(ApiError::forbidden(
                "The request is missing its security token. Reload the page.",
            ));
        }
        // Sliding expiry, written at most once an hour, never past the
        // session's maximum length.
        let until = session_until(&ready, session.created_at, now);
        if until - session.expires_at > 3600 {
            ready
                .db
                .refresh_session(&session.token_hash, now, until)
                .await?;
        }
        let ip = ClientIp::from_parts(parts, ready.config.server.behind_proxy);
        let authed = Authed {
            user,
            session: Some(session.clone()),
            ready,
            ip,
            now,
        };
        Ok(SignedIn(authed, session))
    }
}

/// When a session created at `created_at` and used `now` expires: a
/// `SESSION_TTL_HOURS` after its last use, `SESSION_MAX_DAYS` after its
/// creation at the latest.
fn session_until(ready: &Ready, created_at: i64, now: i64) -> i64 {
    let seconds = |d: std::time::Duration| i64::try_from(d.as_secs()).unwrap_or(i64::MAX);
    now.saturating_add(seconds(ready.config.session_ttl))
        .min(created_at.saturating_add(seconds(ready.config.session_max)))
}

/// An [`Authed`] admin; `403` for everyone else.
#[derive(Clone, Debug)]
pub struct Admin(pub Authed);

impl FromRequestParts<App> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Admin, ApiError> {
        let authed = Authed::from_request_parts(parts, app).await?;
        if authed.user.role == hywarp_db::Role::Admin {
            Ok(Admin(authed))
        } else {
            Err(ApiError::forbidden("Only admins can do that."))
        }
    }
}

/// A JSON body whose problems answer as problem+json `400`.
#[derive(Debug)]
pub struct Body<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Body<T>, ApiError> {
        axum::Json::<T>::from_request(req, state)
            .await
            .map(|json| Body(json.0))
            .map_err(|rejection| ApiError::new(rejection.status(), rejection.body_text()))
    }
}

/// The Content Security Policy without a CAPTCHA: everything from this
/// origin, no frames from anywhere else, no inline scripts.
const STRICT_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
     font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'; \
     object-src 'none'";

/// [`STRICT_CSP`] opened for one CAPTCHA provider's widget and nothing
/// else (ADR 0020): its scripts, its frames and, where it documents them,
/// its styles and connections.
fn captcha_csp(provider: hywarp_config::CaptchaProvider) -> HeaderValue {
    let sources = provider.sources();
    let also = |hosts: &[&str]| {
        hosts
            .iter()
            .map(|host| format!(" {host}"))
            .collect::<String>()
    };
    let policy = format!(
        "default-src 'self'; script-src 'self'{script}; style-src 'self' 'unsafe-inline'{style}; \
         img-src 'self' data:; font-src 'self' data:; connect-src 'self'{connect}; frame-src 'self'{frame}; \
         frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'",
        script = also(sources.script),
        style = also(sources.style),
        connect = also(sources.connect),
        frame = also(sources.frame),
    );
    // The sources are constants of plain ASCII, so this never falls back.
    HeaderValue::try_from(policy).unwrap_or(HeaderValue::from_static(STRICT_CSP))
}

/// Security headers on every answer (docs/SECURITY_MODEL.md), and
/// `no-store` on the API, except `GET /api/v1/site`, which sets its own. Only the Content Security Policy and the
/// Referrer Policy may be set by a handler, to a stricter one of its own
/// (the QR code's, the preview's); the others replace whatever a handler
/// set.
async fn security_headers(State(app): State<App>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let api = path.starts_with("/api/");
    let (https, captcha) = match &*app.inner.mode.read().await {
        Mode::Ready(ready) => (
            ready.config.server.public_url.is_https(),
            ready
                .config
                .captcha
                .as_ref()
                .map(|captcha| captcha.provider),
        ),
        Mode::Setup(_) => (false, None),
    };
    let mut response = next.run(req).await;
    let headers = response.headers_mut();
    let defaults = [
        (
            header::CONTENT_SECURITY_POLICY,
            captcha.map_or(HeaderValue::from_static(STRICT_CSP), captcha_csp),
        ),
        (
            header::REFERRER_POLICY,
            HeaderValue::from_static("strict-origin-when-cross-origin"),
        ),
    ];
    for (name, value) in defaults {
        headers.entry(name).or_insert(value);
    }
    let forced = [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (
            header::HeaderName::from_static("permissions-policy"),
            "camera=(), microphone=(), geolocation=(), payment=()",
        ),
        (
            header::HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
    ];
    for (name, value) in forced {
        headers.insert(name, HeaderValue::from_static(value));
    }
    if https {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000; includeSubDomains"),
        );
    }
    if api && path != "/api/v1/site" {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

/// One log line per request. The query string is left out: it can carry
/// tokens.
async fn access_log(req: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let response = next.run(req).await;
    // Computed outside the macro, which skips its fields when nothing logs.
    let status = response.status().as_u16();
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    tracing::info!(%method, path, status, ms, "request");
    response
}

async fn healthz() -> Response {
    axum::Json(serde_json::json!({"status": "ok", "version": env!("CARGO_PKG_VERSION")}))
        .into_response()
}

async fn readyz(State(app): State<App>) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    ready
        .db
        .ping()
        .await
        .map_err(|err| {
            tracing::warn!(%err, "readiness check failed");
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "The database does not answer. Try again in a moment.",
            )
        })
        .map(|()| axum::Json(serde_json::json!({"status": "ready"})).into_response())
}

async fn api_not_found() -> ApiError {
    ApiError::not_found()
}

/// Every route.
pub fn router(app: App) -> Router {
    let api = Router::new()
        .route("/setup/status", get(setup::status))
        .route("/setup/unlock", post(setup::unlock))
        .route("/setup/server", post(setup::server))
        .route("/setup/database", post(setup::database))
        .route("/setup/admin", post(setup::admin))
        .route("/setup/review", get(setup::review))
        .route("/setup/install", post(setup::install))
        .route("/auth/login", post(auth::login))
        .route("/auth/login/totp", post(auth::login_totp))
        .route("/auth/session", get(auth::session))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/sign-up", post(auth::sign_up))
        .route("/auth/captcha", get(captcha::status))
        .route("/auth/sso", get(sso::status))
        .route("/site", get(public::site))
        .route("/auth/sso/start", get(sso::start))
        .route("/auth/sso/callback", get(sso::callback))
        .route("/auth/password/forgot", post(email::forgot))
        .route("/auth/password/reset", post(email::reset))
        .route("/auth/verify", post(email::verify))
        .route("/me", patch(auth::update_me))
        .route("/me/password", post(auth::change_password))
        .route("/me/totp/setup", post(auth::totp_setup))
        .route("/me/totp/enable", post(auth::totp_enable))
        .route("/me/totp/disable", post(auth::totp_disable))
        .route("/users", get(users::list).post(users::create))
        .route("/audit", get(audit::list))
        .route("/me/tokens", get(tokens::mine).post(tokens::create))
        .route("/me/tokens/{id}", delete(tokens::revoke_mine))
        .route("/tokens", get(tokens::all))
        .route("/tokens/{id}", delete(tokens::revoke_any))
        .route("/users/deleted", get(users::deleted))
        .route("/users/{id}", patch(users::update).delete(users::delete))
        .route("/users/{id}/restore", post(users::restore))
        .route("/users/{id}/history", get(users::history))
        .route("/workspaces", get(links::workspaces))
        .route(
            "/workspaces/{id}/links",
            get(links::list).post(links::create),
        )
        .route("/workspaces/{id}/links/deleted", get(links::deleted))
        .route("/workspaces/{id}/summary", get(dashboard::summary))
        // The one route that takes more than small JSON: a CSV file.
        .route(
            "/workspaces/{id}/links.csv",
            get(links_csv::export)
                .post(links_csv::import)
                .layer(DefaultBodyLimit::max(links_csv::BODY_MAX)),
        )
        .route(
            "/links/{id}",
            get(links::get_one)
                .patch(links::update)
                .delete(links::delete),
        )
        .route("/links/{id}/restore", post(links::restore))
        .route("/links/{id}/history", get(links::history))
        .route("/links/{id}/stats", get(links::stats))
        .route("/links/{id}/analytics", get(analytics::summary))
        .route("/links/{id}/clicks", get(analytics::clicks))
        .route("/links/{id}/clicks.csv", get(analytics::export))
        .route(brief::SCREEN_ROUTE, post(brief::screen))
        .route("/links/{id}/qr.svg", get(links::qr))
        .route("/workspaces/{id}/tags", get(tags::list).post(tags::create))
        .route("/workspaces/{id}/tags/deleted", get(tags::deleted))
        .route("/tags/{id}", patch(tags::rename).delete(tags::delete))
        .route("/tags/{id}/restore", post(tags::restore))
        .route("/tags/{id}/history", get(tags::history))
        .route("/organizations", post(organizations::create))
        .route("/organizations/deleted", get(organizations::deleted))
        .route(
            "/organizations/{id}",
            get(organizations::get_one)
                .patch(organizations::update)
                .delete(organizations::delete),
        )
        .route("/organizations/{id}/restore", post(organizations::restore))
        .route(
            "/organizations/{id}/transfer",
            post(organizations::transfer),
        )
        .route("/organizations/{id}/activity", get(organizations::activity))
        .route(
            "/organizations/{id}/link-defaults",
            axum::routing::put(organizations::set_link_defaults),
        )
        .route(
            "/organizations/{id}/tokens",
            get(organization_tokens::list).post(organization_tokens::create),
        )
        .route(
            "/organizations/{id}/tokens/{token_id}",
            delete(organization_tokens::revoke),
        )
        // Takes an image instead of small JSON, up to its own limit.
        .route(
            "/organizations/{id}/logo",
            get(organizations::logo)
                .put(organizations::set_logo)
                .delete(organizations::remove_logo)
                .layer(DefaultBodyLimit::max(organizations::LOGO_BODY_MAX)),
        )
        .route("/organizations/{id}/history", get(organizations::history))
        .route("/organizations/{id}/members", get(organizations::members))
        .route(
            "/organizations/{id}/members/history",
            get(organizations::member_history),
        )
        .route(
            "/organizations/{id}/members/{user_id}",
            patch(organizations::set_role).delete(organizations::remove),
        )
        .route(
            "/organizations/{id}/invitations",
            get(organizations::invitations).post(organizations::invite),
        )
        .route(
            "/organizations/{id}/invitations/{invitation_id}",
            delete(organizations::revoke),
        )
        .route(
            "/organizations/{id}/invitations/{invitation_id}/resend",
            post(organizations::resend),
        )
        .route("/invitations/lookup", post(organizations::lookup))
        .route("/invitations/accept", post(organizations::accept))
        .route(
            "/admin/blocked-hosts",
            get(abuse::blocked_hosts).post(abuse::block_host),
        )
        .route(
            "/admin/blocked-hosts/deleted",
            get(abuse::deleted_blocked_hosts),
        )
        .route("/admin/blocked-hosts/{id}", delete(abuse::unblock_host))
        .route(
            "/admin/blocked-hosts/{id}/restore",
            post(abuse::restore_blocked_host),
        )
        .route(
            "/admin/blocked-hosts/{id}/history",
            get(abuse::blocked_host_history),
        )
        .route(
            "/admin/takedowns",
            get(abuse::takedowns).post(abuse::take_down),
        )
        .route("/admin/takedowns/lifted", get(abuse::lifted_takedowns))
        .route("/admin/takedowns/{id}", delete(abuse::lift))
        .route(
            "/admin/takedowns/{id}/restore",
            post(abuse::restore_takedown),
        )
        .route(
            "/admin/takedowns/{id}/history",
            get(abuse::takedown_history),
        )
        .route(
            "/admin/organizations/ownerless",
            get(organizations::ownerless),
        )
        .route(
            "/admin/organizations/{id}/owner",
            post(organizations::appoint),
        )
        .fallback(api_not_found);
    let api = api.route_layer(middleware::from_fn_with_state(app.clone(), metrics::track));
    let routes = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz));
    let routes = routes
        .route_layer(middleware::from_fn_with_state(app.clone(), metrics::track))
        .route("/metrics", get(metrics::serve));
    routes
        .nest("/api/v1", api)
        .route("/api/{*rest}", axum::routing::any(api_not_found))
        .fallback(links::redirect_or_asset)
        .layer(middleware::from_fn_with_state(
            app.clone(),
            links::short_host,
        ))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(
            app.clone(),
            security_headers,
        ))
        .layer(middleware::from_fn(access_log))
        .with_state(app)
}

/// Serves `app` on `listener` until `shutdown` resolves, then finishes the
/// requests in flight.
pub async fn serve(
    listener: tokio::net::TcpListener,
    app: App,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    axum::serve(
        listener,
        router(app).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await
}

#[cfg(test)]
mod tests;
