// SPDX-License-Identifier: AGPL-3.0-or-later

//! The queue between the redirect and the database writes of click
//! statistics (docs/adr/0013-click-statistics.md).
//!
//! A redirect offers its click to a bounded channel and goes on. One
//! background worker drains the channel and records the clicks one by one,
//! so a flood of redirects can hold at most [`CAPACITY`] clicks in memory
//! and at most one database connection, however slow the database is. A
//! click offered to a full queue is dropped and counted as lost.
//!
//! With detailed analytics on (docs/adr/0022-detailed-analytics.md) the
//! worker also keeps a row of the click, with the visitor's key of the day,
//! and the screen size a browser reports afterwards goes through the same
//! queue, so it always finds its row written.

use std::net::IpAddr;
use std::sync::{Arc, OnceLock};

use hywarp_db::{Click, NewVisit};
use hywarp_links::agent;
use tokio::sync::{Mutex, mpsc};

use crate::metrics::Metrics;
use crate::{Random, Ready};

/// Clicks that can wait for the worker: about a hundred kilobytes of memory
/// (about a megabyte with detailed analytics, which queue the user agent
/// too), and a burst of a few seconds at the few hundred clicks a second
/// one worker records. A longer flood loses the surplus; a redirect never
/// waits.
pub(crate) const CAPACITY: usize = 1024;

/// A click waiting to be recorded.
pub(crate) struct Pending {
    pub(crate) ready: Ready,
    pub(crate) link_id: i64,
    pub(crate) at: i64,
    pub(crate) host: String,
    pub(crate) bot: bool,
    /// What detailed analytics keep of the visitor; `None` while they are
    /// off.
    pub(crate) detail: Option<Detail>,
}

/// The visitor of a click, as detailed analytics keep them.
pub(crate) struct Detail {
    /// The address, when the connection or the proxy told one.
    pub(crate) ip: Option<IpAddr>,
    /// The `User-Agent`, already capped.
    pub(crate) user_agent: String,
    /// SHA-256 of the token the browser reports its screen size with.
    pub(crate) screen_token: Option<String>,
}

/// A screen size a browser reported for an earlier click.
pub(crate) struct Screen {
    pub(crate) ready: Ready,
    /// SHA-256 of the token the report came with.
    pub(crate) token_hash: String,
    pub(crate) width: i64,
    pub(crate) height: i64,
    /// Unix seconds the report came in.
    pub(crate) at: i64,
}

/// How long after its click a screen size is still accepted, in seconds.
pub(crate) const SCREEN_TOKEN_SECONDS: i64 = 300;

/// What waits in the queue.
pub(crate) enum Job {
    Click(Pending),
    Screen(Screen),
}

/// The queue, with its worker started on first use (inside the runtime).
pub(crate) struct Clicks {
    pub(crate) sender: OnceLock<mpsc::Sender<Job>>,
    pub(crate) metrics: Arc<Mutex<Metrics>>,
    /// Where the secrets of the days come from.
    random: Random,
}

impl Clicks {
    pub(crate) fn new(metrics: Arc<Mutex<Metrics>>, random: Random) -> Clicks {
        Clicks {
            sender: OnceLock::new(),
            metrics,
            random,
        }
    }

    /// Queues a click; a full queue drops it and counts it as lost. Never
    /// waits for the database.
    pub(crate) async fn count(&self, pending: Pending) {
        self.offer(Job::Click(pending)).await;
    }

    /// Queues a reported screen size, behind the click it belongs to.
    pub(crate) async fn screen(&self, screen: Screen) {
        self.offer(Job::Screen(screen)).await;
    }

    async fn offer(&self, job: Job) {
        let sender = self.sender.get_or_init(|| {
            let (sender, receiver) = mpsc::channel(CAPACITY);
            tokio::spawn(work(receiver, self.metrics.clone(), self.random.clone()));
            sender
        });
        if sender.try_send(job).is_err() {
            lost(&self.metrics, None).await;
        }
    }
}

/// The secret of the UTC day the worker made visitor keys with last.
struct Salt {
    random: Random,
    day: Option<(i64, String)>,
}

impl Salt {
    /// The secret of `day`: the one in memory, or the one the database
    /// keeps for every server, made of fresh random bytes if it has none.
    async fn of(&mut self, db: &hywarp_db::Db, day: i64, now: i64) -> Result<&str, String> {
        if self.day.as_ref().is_none_or(|(known, _)| *known != day) {
            let mut bytes = [0u8; 32];
            (self.random)(&mut bytes).map_err(|err| err.to_string())?;
            let candidate = hywarp_auth::encode_token(&bytes);
            let salt = db
                .visitor_salt(day, &candidate, now)
                .await
                .map_err(|err| err.to_string())?;
            self.day = Some((day, salt));
        }
        Ok(self.day.as_ref().map_or("", |(_, salt)| salt.as_str()))
    }
}

/// Records what is queued until every sender is gone. A failure loses
/// that click only; the worker goes on.
pub(crate) async fn work(
    mut receiver: mpsc::Receiver<Job>,
    metrics: Arc<Mutex<Metrics>>,
    random: Random,
) {
    let mut salt = Salt { random, day: None };
    while let Some(job) = receiver.recv().await {
        let recorded = match job {
            Job::Click(pending) => record(&pending, &mut salt).await,
            Job::Screen(screen) => screen
                .ready
                .db
                .set_visit_screen(
                    &screen.token_hash,
                    screen.width,
                    screen.height,
                    screen.at - SCREEN_TOKEN_SECONDS,
                )
                .await
                .map(drop)
                .map_err(|err| err.to_string()),
        };
        if let Err(err) = recorded {
            lost(&metrics, Some(&err)).await;
        }
    }
}

/// Counts a click and, with detailed analytics on, keeps its row: the
/// device, system and browser read from the user agent, the place the
/// GeoIP database gives for the address, and the visitor's key of the day.
/// All of it happens here, after the redirect was answered.
async fn record(pending: &Pending, salt: &mut Salt) -> Result<(), String> {
    let db = &pending.ready.db;
    db.record_click(&Click {
        link_id: pending.link_id,
        at: pending.at,
        referrer_host: &pending.host,
        bot: pending.bot,
    })
    .await
    .map_err(|err| err.to_string())?;
    let Some(detail) = &pending.detail else {
        return Ok(());
    };
    let seen = agent::classify(&detail.user_agent);
    // The database in use now: a download may replace it at any time.
    let geo = pending.ready.geo.current().await;
    let place = detail
        .ip
        .zip(geo)
        .map(|(ip, geo)| geo.place(ip))
        .unwrap_or_default();
    let ip = detail.ip.map(|ip| ip.to_string()).unwrap_or_default();
    let day = pending.at.div_euclid(86_400);
    let salt = salt.of(db, day, pending.at).await?;
    let visitor = visitor_key(salt, &ip, &detail.user_agent);
    db.record_visit(&NewVisit {
        link_id: pending.link_id,
        at: pending.at,
        ip: &ip,
        user_agent: &detail.user_agent,
        device: seen.device.as_str(),
        os: seen.system,
        browser: seen.browser,
        referrer_host: &pending.host,
        bot: pending.bot,
        country: &place.country,
        city: &place.city,
        lat_tenths: place.lat_tenths,
        lon_tenths: place.lon_tenths,
        screen_token: detail.screen_token.as_deref(),
        visitor: &visitor,
    })
    .await
    .map(drop)
    .map_err(|err| err.to_string())
}

/// The key one visitor has on one UTC day: the SHA-256, in hex, of the
/// day's secret, the address and the user agent, a line each (neither
/// holds a line break). The same visitor has another key the next day, and
/// once the day's secret is deleted no key of that day can be made again
/// from an address and a user agent.
pub(crate) fn visitor_key(salt: &str, ip: &str, user_agent: &str) -> String {
    hywarp_auth::digest_hex(format!("{salt}\n{ip}\n{user_agent}").as_bytes())
}

/// Counts a lost click and logs it only now and then, so a flood or a
/// database outage cannot flood the log. `reason` is `None` for a click
/// dropped by a full queue.
async fn lost(metrics: &Mutex<Metrics>, reason: Option<&str>) {
    let total = metrics.lock().await.click_lost();
    if should_log(total) {
        match reason {
            Some(reason) => tracing::warn!(reason, total, "click not recorded"),
            None => tracing::warn!(total, "click queue full, clicks dropped"),
        }
    }
}

/// Whether the `total`th lost click is logged: the 1st, 2nd, 4th, 8th and
/// so on, so a million losses write about twenty lines.
pub(crate) fn should_log(total: u64) -> bool {
    total.is_power_of_two()
}
