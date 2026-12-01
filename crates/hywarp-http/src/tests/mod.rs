// SPDX-License-Identifier: AGPL-3.0-or-later

//! In-process tests of every route through the real router.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

use axum::body::Body as AxumBody;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use hywarp_db::testkit::{self, TestDb};
use hywarp_db::{NewUser, Role};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;

mod abuse;
mod analytics;
mod api;
mod audit;
mod captcha;
mod clicks;
mod dashboard;
mod edges;
mod email;
mod faults;
mod geo_archive;
mod geo_maxmind;
mod geo_update;
mod history;
mod instances;
mod link_defaults;
mod links;
mod links_csv;
mod metrics;
mod mobile_only;
mod org_faults;
mod org_tokens;
mod organization_settings;
mod organizations;
mod policy;
mod privacy;
mod public;
mod setup_flow;
mod sign_up;
mod soft_delete;
mod sso;
mod succession;
mod tags;
mod tokens;
mod units;

pub(crate) const START: i64 = 1_700_000_000;
pub(crate) const PASSWORD: &str = "correct horse battery";

/// A clock tests move by hand, and randomness they can turn off or fix at
/// zeros.
pub(crate) struct TestClock(
    Arc<AtomicI64>,
    Arc<AtomicBool>,
    Arc<AtomicBool>,
    Arc<AtomicI64>,
);

impl TestClock {
    pub(crate) fn new() -> (TestClock, Runtime) {
        let now = Arc::new(AtomicI64::new(START));
        let broken = Arc::new(AtomicBool::new(false));
        let zeros = Arc::new(AtomicBool::new(false));
        // Below zero: off; otherwise the byte every buffer is filled with
        // next, one more each time.
        let counting = Arc::new(AtomicI64::new(-1));
        let (seen, off, fixed, count) =
            (now.clone(), broken.clone(), zeros.clone(), counting.clone());
        let runtime = Runtime {
            clock: Arc::new(move || seen.load(Ordering::SeqCst)),
            random: Arc::new(move |buf| {
                let next = count.load(Ordering::SeqCst);
                if off.load(Ordering::SeqCst) {
                    Err(hywarp_auth::CryptoError::Randomness)
                } else if fixed.load(Ordering::SeqCst) {
                    buf.fill(0);
                    Ok(())
                } else if next >= 0 {
                    count.fetch_add(1, Ordering::SeqCst);
                    buf.fill(u8::try_from(next % 256).unwrap());
                    Ok(())
                } else {
                    hywarp_auth::fill_random(buf)
                }
            }),
            totp_policy: TotpPolicy::Optional,
            captcha_verify_url: None,
            geoip_updates: crate::GeoipUpdates::standard(),
        };
        (TestClock(now, broken, zeros, counting), runtime)
    }

    /// Every buffer of random bytes is one byte repeated from now on: 0,
    /// then 1, and so on.
    pub(crate) fn count_randomness(&self) {
        self.3.store(0, Ordering::SeqCst);
    }

    pub(crate) fn break_randomness(&self) {
        self.1.store(true, Ordering::SeqCst);
    }

    /// Every random byte is zero from now on.
    pub(crate) fn fix_randomness(&self) {
        self.2.store(true, Ordering::SeqCst);
    }

    pub(crate) fn advance(&self, seconds: i64) {
        self.0.fetch_add(seconds, Ordering::SeqCst);
    }

    pub(crate) fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// What a call answered.
pub(crate) struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub bytes: Vec<u8>,
}

impl Answer {
    pub(crate) fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or(Value::Null)
    }

    pub(crate) fn header(&self, name: header::HeaderName) -> &str {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }
}

/// A browser: keeps cookies and the CSRF token.
pub(crate) struct Client {
    pub router: Router,
    pub cookies: HashMap<String, String>,
    pub csrf: Option<String>,
    pub ip: &'static str,
}

impl Client {
    pub(crate) fn new(router: Router) -> Client {
        Client {
            router,
            cookies: HashMap::new(),
            csrf: None,
            ip: "10.0.0.1",
        }
    }

    pub(crate) async fn call(&mut self, method: Method, path: &str, body: Option<Value>) -> Answer {
        self.call_with(method, path, body, &[]).await
    }

    pub(crate) async fn call_with(
        &mut self,
        method: Method,
        path: &str,
        body: Option<Value>,
        extra: &[(&str, &str)],
    ) -> Answer {
        let body = body.map(|body| ("application/json", body.to_string().into_bytes()));
        self.send(method, path, body, extra).await
    }

    /// A call with a body of any type, as `(content type, bytes)`.
    pub(crate) async fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<(&str, Vec<u8>)>,
        extra: &[(&str, &str)],
    ) -> Answer {
        let mut builder = Request::builder().method(method).uri(path);
        if !self.cookies.is_empty() {
            let cookie = self
                .cookies
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; ");
            builder = builder.header(header::COOKIE, cookie);
        }
        if let Some(csrf) = &self.csrf {
            builder = builder.header("x-csrf-token", csrf);
        }
        for (name, value) in extra {
            builder = builder.header(*name, *value);
        }
        let body = match body {
            Some((content_type, bytes)) => {
                builder = builder.header(header::CONTENT_TYPE, content_type);
                AxumBody::from(bytes)
            }
            None => AxumBody::empty(),
        };
        let mut request = builder.body(body).unwrap();
        let addr: std::net::SocketAddr = format!("{}:5000", self.ip).parse().unwrap();
        request
            .extensions_mut()
            .insert(axum::extract::ConnectInfo(addr));
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        for value in headers.get_all(header::SET_COOKIE) {
            let text = value.to_str().unwrap();
            let (pair, _) = text.split_once(';').unwrap();
            let (name, value) = pair.split_once('=').unwrap();
            if text.contains("Max-Age=0") {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.into(), value.into());
            }
        }
        let bytes = response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec();
        let answer = Answer {
            status,
            headers,
            bytes,
        };
        if let Some(csrf) = answer.json().get("csrf_token").and_then(Value::as_str) {
            self.csrf = Some(csrf.to_string());
        }
        answer
    }
}

/// A configured application over a fresh SQLite database.
pub(crate) struct World {
    pub app: App,
    pub clock: TestClock,
    pub t: TestDb,
}

impl World {
    pub(crate) async fn new() -> World {
        World::with_env(&[]).await
    }

    pub(crate) async fn with_env(extra: &[(&str, &str)]) -> World {
        World::build(extra, TotpPolicy::Optional).await
    }

    /// A world whose project requires two-factor sign-in by `policy`.
    pub(crate) async fn with_policy(policy: TotpPolicy) -> World {
        World::build(&[], policy).await
    }

    async fn build(extra: &[(&str, &str)], policy: TotpPolicy) -> World {
        World::build_on(testkit::sqlite().await, extra, policy).await
    }

    /// A world on every engine available, with `extra` settings.
    pub(crate) async fn every_engine(extra: &[(&str, &str)]) -> Vec<World> {
        let mut worlds = Vec::new();
        for t in testkit::all().await {
            worlds.push(World::build_on(t, extra, TotpPolicy::Optional).await);
        }
        worlds
    }

    /// Which engine this world runs on, for assertion messages.
    pub(crate) fn engine(&self) -> String {
        format!("{:?}", self.t.db.backend().kind())
    }

    async fn build_on(t: TestDb, extra: &[(&str, &str)], policy: TotpPolicy) -> World {
        World::build_with(t, extra, policy, None).await
    }

    /// A world on `t` whose CAPTCHA tokens are checked at `verify_url`,
    /// a provider the test runs.
    pub(crate) async fn with_captcha(t: TestDb, extra: &[(&str, &str)], verify_url: &str) -> World {
        World::build_with(t, extra, TotpPolicy::Optional, Some(verify_url.into())).await
    }

    async fn build_with(
        t: TestDb,
        extra: &[(&str, &str)],
        policy: TotpPolicy,
        captcha_verify_url: Option<String>,
    ) -> World {
        let mut env = HashMap::from([(
            "DATABASE_URL".to_string(),
            t.database.url().expose().to_string(),
        )]);
        for (k, v) in extra {
            env.insert(k.to_string(), v.to_string());
        }
        // A test that names a GeoIP database gets the test one, as
        // `city.mmdb` in its folder.
        if env.contains_key("GEOIP_DATABASE") {
            crate::testkit::write_city_database(t.dir.path());
        }
        let config = hywarp_config::load(t.dir.path(), &env).unwrap().unwrap();
        let geo = Arc::new(crate::GeoIp::new(
            Geo::configured(&config).unwrap(),
            config.analytics.geoip_download.is_some(),
        ));
        let (clock, mut source) = TestClock::new();
        source.totp_policy = policy;
        source.captcha_verify_url = captcha_verify_url;
        let app = App::ready(
            Ready {
                db: t.db.clone(),
                config: Arc::new(config),
                geo,
            },
            source,
        );
        World { app, clock, t }
    }

    /// The GeoIP database holder the application uses.
    pub(crate) async fn geo(&self) -> Arc<GeoIp> {
        match &*self.app.inner.mode.read().await {
            Mode::Ready(ready) => ready.geo.clone(),
            Mode::Setup(_) => unreachable!("not set up"),
        }
    }

    pub(crate) fn client(&self) -> Client {
        Client::new(router(self.app.clone()))
    }

    /// A second server of this installation: the same configuration and
    /// clock, a pool of its own on the same database, and nothing else in
    /// common (docs/adr/0024-several-instances.md).
    pub(crate) async fn twin(&self) -> App {
        let ready = self.app.ready_state().await.unwrap();
        let db = hywarp_db::Db::connect(&self.t.database).await.unwrap();
        App::ready(Ready { db, ..ready }, self.app.inner.runtime.clone())
    }

    pub(crate) async fn user(&self, email: &str, role: Role) -> hywarp_db::User {
        let hash = hywarp_auth::hash_password(PASSWORD).unwrap();
        self.t
            .db
            .create_user(&NewUser {
                email,
                name: "Test User",
                role,
                password_hash: &hash,
                change: hywarp_db::Change {
                    at: START,
                    by: None,
                },
                email_verified: true,
            })
            .await
            .unwrap()
    }

    /// A client signed in as a new user.
    pub(crate) async fn signed_in(&self, email: &str, role: Role) -> (Client, hywarp_db::User) {
        let user = self.user(email, role).await;
        let mut client = self.client();
        let answer = client
            .call(
                Method::POST,
                "/api/v1/auth/login",
                Some(json!({"email": email, "password": PASSWORD})),
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
        (client, user)
    }
}

thread_local! {
    /// The log lines of this thread's test, once it asked for them.
    static LOGGED: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
}

/// Keeps the log lines of the tests that ask for them, each on its own
/// thread; every other test logs to nobody, as before.
struct Logs;

impl tracing::Subscriber for Logs {
    /// Asked again for every line, since the answer differs by thread.
    fn register_callsite(
        &self,
        _: &'static tracing::Metadata<'static>,
    ) -> tracing::subscriber::Interest {
        tracing::subscriber::Interest::sometimes()
    }

    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        LOGGED.with_borrow(Option::is_some)
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = LogLine(String::new());
        event.record(&mut line);
        LOGGED.with_borrow_mut(|lines| lines.iter_mut().for_each(|l| l.push(line.0.clone())));
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

/// A log line as `field=value` pairs.
struct LogLine(String);

impl tracing::field::Visit for LogLine {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write as _;
        let _ = write!(self.0, "{}={value:?};", field.name());
    }
}

/// From now on, what this test logs is kept for [`logged`]. The test must
/// run on one thread, as `#[tokio::test]` does.
pub(crate) fn capture_logs() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| tracing::subscriber::set_global_default(Logs).unwrap());
    LOGGED.set(Some(Vec::new()));
}

/// The lines logged since [`capture_logs`].
pub(crate) fn logged() -> Vec<String> {
    LOGGED.take().unwrap_or_default()
}

pub(crate) fn problem(answer: &Answer, status: StatusCode) -> Value {
    assert_eq!(answer.status, status, "{:?}", answer.json());
    assert_eq!(
        answer.header(header::CONTENT_TYPE),
        "application/problem+json"
    );
    let json = answer.json();
    assert_eq!(json["status"], status.as_u16());
    json
}
