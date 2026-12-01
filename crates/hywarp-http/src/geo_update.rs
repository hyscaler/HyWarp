// SPDX-License-Identifier: AGPL-3.0-or-later

//! Keeps DB-IP's free IP to City Lite database current, for an
//! installation with detailed analytics on and no `GEOIP_DATABASE` of its
//! own (docs/adr/0022-detailed-analytics.md).
//!
//! DB-IP publishes the file once a month at
//! `https://download.db-ip.com/free/dbip-city-lite-YYYY-MM.mmdb.gz`, under
//! CC BY 4.0. The server looks once a day whether it has this month's
//! file, or last month's while this month's is not out, and fetches the
//! one it lacks. A failure is logged and retried after an hour, then two,
//! four and so on, never later than the next daily look.
//!
//! All of it runs in the background: the server starts and redirects
//! without it, and until a file is in place no place is kept. A file
//! replaces the one in use only once it has been written to a temporary
//! file in the same folder, opened as the expected MMDB database, and
//! renamed; a failed or corrupt download leaves the previous file and the
//! database in memory as they were.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::http::Request;
use axum::http::header::USER_AGENT;
use http_body_util::Full;
use hywarp_links::{day_label, day_of};

use crate::outbound;
use crate::{Clock, Geo, GeoIp, Ready, Runtime};

/// Where DB-IP publishes its free databases.
pub const DBIP_URL: &str = "https://download.db-ip.com/free/";

/// The start of each file's name, at DB-IP and here.
const PREFIX: &str = "dbip-city-lite-";

/// What DB-IP's city database calls itself.
const KIND: &str = "DBIP-City-Lite";

/// How long a download may take: a slow line still gets the file.
const TIMEOUT: Duration = Duration::from_secs(900);

/// Where and how often the database is fetched, and the bounds a file
/// must keep. Only tests change it.
#[derive(Clone, Debug)]
pub struct GeoipUpdates {
    /// The folder the monthly files are in, with a trailing slash.
    pub url: String,
    /// How long between looks for a new month.
    pub check: Duration,
    /// How long after the first failure the next try comes.
    pub retry: Duration,
    /// Largest compressed file taken, in bytes.
    pub max_download: usize,
    /// Largest database written, decompressed, in bytes.
    pub max_database: u64,
    /// Fewest search tree nodes a whole database has.
    pub min_nodes: u32,
}

impl GeoipUpdates {
    /// DB-IP, once a day, retried after an hour. A file is about 60 MB
    /// compressed and 127 MB open, with millions of nodes; the caps are
    /// about four times that.
    pub fn dbip() -> GeoipUpdates {
        GeoipUpdates {
            url: DBIP_URL.to_string(),
            check: Duration::from_secs(86_400),
            retry: Duration::from_secs(3_600),
            max_download: 268_435_456,
            max_database: 536_870_912,
            min_nodes: 100_000,
        }
    }
}

/// What one look found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Checked {
    /// The newest published file is the one in use.
    Current,
    /// A newer file was fetched and is in use.
    Fetched,
    /// Something failed; it was logged.
    Failed,
}

/// Starts keeping the downloaded database of `ready` current, when its
/// configuration has the server download one.
pub fn update_geoip(ready: &Ready, runtime: &Runtime) -> Option<tokio::task::JoinHandle<()>> {
    let dir = ready.config.analytics.geoip_download.clone()?;
    let (geo, updates, clock) = (
        ready.geo.clone(),
        runtime.geoip_updates.clone(),
        runtime.clock.clone(),
    );
    Some(tokio::spawn(keep_current(geo, dir, updates, clock)))
}

/// Looks for a new file, and again after each [`delay`], for as long as
/// the server runs.
pub(crate) async fn keep_current(
    geo: Arc<GeoIp>,
    dir: PathBuf,
    updates: GeoipUpdates,
    clock: Clock,
) {
    let mut failures = 0u32;
    loop {
        failures = match check(&geo, &dir, &updates, clock()).await {
            Checked::Failed => failures.saturating_add(1),
            Checked::Current | Checked::Fetched => 0,
        };
        tokio::time::sleep(delay(failures, &updates)).await;
    }
}

/// How long to wait after `failures` failures in a row: the time between
/// looks without any, else the retry time doubled for each failure after
/// the first, never longer than the time between looks.
pub(crate) fn delay(failures: u32, updates: &GeoipUpdates) -> Duration {
    if failures == 0 {
        return updates.check;
    }
    let factor = 2u32.saturating_pow(failures - 1);
    updates.retry.saturating_mul(factor).min(updates.check)
}

/// `YYYY-MM` of a day number.
fn month_of(day: i64) -> String {
    day_label(day).chars().take(7).collect()
}

/// This month and the one before it at `now`, as `YYYY-MM`.
pub(crate) fn months(now: i64) -> [String; 2] {
    let today = day_of(now);
    let first = (0..31)
        .map(|back| today - back)
        .find(|day| day_label(*day).ends_with("-01"))
        .unwrap_or(today);
    [month_of(today), month_of(first - 1)]
}

/// The file of `month` in `dir`.
fn file_of(dir: &Path, month: &str) -> PathBuf {
    dir.join(format!("{PREFIX}{month}.mmdb"))
}

/// The month of the newest database file in `dir`, if there is one.
pub(crate) fn newest(dir: &Path) -> Option<String> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let month = name.strip_prefix(PREFIX)?.strip_suffix(".mmdb")?;
            Some(month.to_string())
        })
        .filter(|month| month.len() == 7)
        .max()
}

/// One look: loads the newest file in `dir` while none is in use, then
/// fetches this month's file, or last month's while this month's is not
/// published, when the folder has neither.
pub(crate) async fn check(geo: &GeoIp, dir: &Path, updates: &GeoipUpdates, now: i64) -> Checked {
    if let Err(err) = private_dir(dir) {
        let error = err.to_string();
        tracing::warn!(error, "GeoIP folder not created");
        return Checked::Failed;
    }
    let mut have = newest(dir);
    if geo.current().await.is_none()
        && let Some(month) = have.take()
    {
        let path = file_of(dir, &month);
        match blocking(open_file(path, updates.min_nodes)).await {
            Ok(opened) => {
                geo.replace(opened).await;
                have = Some(month);
            }
            // A file that does not open is fetched again.
            Err(error) => tracing::warn!(error, "GeoIP database not loaded"),
        }
    }
    for month in months(now) {
        if have.as_deref() >= Some(month.as_str()) {
            return Checked::Current;
        }
        match download(updates, &month).await {
            Ok(None) => continue,
            Ok(Some(body)) => {
                let target = file_of(dir, &month);
                return match blocking(install(body, target, updates.clone())).await {
                    Ok(installed) => {
                        geo.replace(installed).await;
                        tracing::info!(month, "GeoIP database updated");
                        Checked::Fetched
                    }
                    Err(error) => {
                        tracing::warn!(error, "GeoIP database not updated");
                        Checked::Failed
                    }
                };
            }
            Err(error) => {
                tracing::warn!(error, "GeoIP database not downloaded");
                return Checked::Failed;
            }
        }
    }
    tracing::warn!("GeoIP database not published for this month or the last");
    Checked::Failed
}

/// Runs `work` off the async threads: decompressing and opening a database
/// takes a second or more.
async fn blocking(
    work: impl FnOnce() -> Result<Geo, String> + Send + 'static,
) -> Result<Geo, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(outbound::fail)
        .and_then(|opened| opened)
}

/// Fetches the compressed file of `month`; `None` while it is not
/// published.
async fn download(updates: &GeoipUpdates, month: &str) -> Result<Option<Bytes>, String> {
    let url = format!("{}{PREFIX}{month}.mmdb.gz", updates.url);
    let request = Request::get(url)
        .header(USER_AGENT, concat!("HyWarp/", env!("CARGO_PKG_VERSION")))
        .body(Full::default())
        .map_err(outbound::fail)?;
    outbound::found(request, TIMEOUT, updates.max_download).await
}

/// Creates `dir`, readable by its owner only.
fn private_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// Opens a database file and checks it is a whole DB-IP city database:
/// at least `min_nodes` nodes.
fn open_file(path: PathBuf, min_nodes: u32) -> impl FnOnce() -> Result<Geo, String> {
    move || {
        let geo = Geo::open(&path)?;
        if geo.kind() != KIND || geo.nodes() < min_nodes {
            return Err(format!(
                "{} is a {} database of {} nodes, not a whole {KIND} one",
                path.display(),
                geo.kind(),
                geo.nodes()
            ));
        }
        Ok(geo)
    }
}

/// Decompresses `body` into a temporary file next to `target`, checks it,
/// renames it to `target` and removes the other months. On any failure
/// the temporary file goes and everything else stays.
fn install(
    body: Bytes,
    target: PathBuf,
    updates: GeoipUpdates,
) -> impl FnOnce() -> Result<Geo, String> {
    move || {
        let part = target.with_extension("mmdb.part");
        let installed = write_part(&body, &part, updates.max_database)
            .and_then(|()| open_file(part.clone(), updates.min_nodes)())
            .and_then(|geo| {
                fs::rename(&part, &target)
                    .map(|()| geo)
                    .map_err(outbound::fail)
            });
        if installed.is_err() {
            let _ = fs::remove_file(&part);
        }
        installed.inspect(|_| remove_others(&target))
    }
}

/// Writes the decompressed `body` to `part`, at most `max` bytes.
fn write_part(body: &[u8], part: &Path, max: u64) -> Result<(), String> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(part).map_err(outbound::fail)?;
    let mut data = flate2::read::GzDecoder::new(body).take(max.saturating_add(1));
    let written = std::io::copy(&mut data, &mut file).map_err(outbound::fail)?;
    if written > max {
        return Err(format!("the database is larger than {max} bytes"));
    }
    file.flush().map_err(outbound::fail)
}

/// Removes the database files of other months than `kept`'s.
fn remove_others(kept: &Path) {
    let dir = kept.parent().unwrap_or(kept);
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path != kept && name.starts_with(PREFIX) && name.ends_with(".mmdb") {
            let _ = fs::remove_file(&path);
        }
    }
}
