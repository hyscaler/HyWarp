// SPDX-License-Identifier: AGPL-3.0-or-later

//! Keeps MaxMind's GeoLite2 City current, for an installation with
//! detailed analytics on, a MaxMind account (`MAXMIND_ACCOUNT_ID`,
//! `MAXMIND_LICENSE_KEY`) and no `GEOIP_DATABASE` of its own
//! (docs/adr/0022-detailed-analytics.md).
//!
//! Each look asks for the SHA-256 of the newest archive
//! (`?suffix=tar.gz.sha256`) and fetches the archive (`?suffix=tar.gz`)
//! only when that differs from the one in use. Both requests carry the
//! account in HTTP basic authentication and are redirected once, to a
//! signed address on MaxMind's storage; no other redirect is followed. The
//! archive must match the checksum, and only `GeoLite2-City.mmdb` is taken
//! from it (`geo_archive`). It then goes in place as DB-IP's file does
//! (`geo_update`): a temporary file, opened as a whole `GeoLite2-City`
//! database, renamed.
//!
//! MaxMind's licence allows a GeoLite2 file for 30 days after a newer one
//! is out. MaxMind publishes about twice a week, so a file built more than
//! 30 days ago is taken out of use and deleted, whether or not a newer one
//! could be fetched.

use std::fs;
use std::io::Read;
use std::path::Path;

use axum::body::Bytes;
use axum::http::header::{AUTHORIZATION, USER_AGENT};
use axum::http::{HeaderValue, Request, StatusCode};
use http_body_util::Full;
use hywarp_config::MaxMind;
use sha2::{Digest, Sha256};

use crate::geo_archive::{GEOLITE2_CITY, geolite2_city_from_tar};
use crate::geo_update::{self, Checked, GeoipUpdates, TIMEOUT};
use crate::{GeoIp, outbound};

/// The database in use, in the download folder.
const DATABASE: &str = "GeoLite2-City.mmdb";

/// The checksum of the archive `DATABASE` came from.
const CHECKSUM: &str = "GeoLite2-City.sha256";

/// Largest checksum file taken: a hash and a file name.
const CHECKSUM_MAX: usize = 1024;

/// How long a GeoLite2 file may be kept after it was built.
pub(crate) const KEEP_SECS: u64 = 30 * 86_400;

/// What the archive may hold besides the database: headers and a few
/// short text files.
const ARCHIVE_EXTRA: u64 = 1 << 20;

/// One look: loads the file in `dir` while none is in use, takes a file
/// that is too old out of use, then fetches the newest archive when its
/// checksum is not the one in use.
pub(crate) async fn check(
    geo: &GeoIp,
    dir: &Path,
    maxmind: &MaxMind,
    updates: &GeoipUpdates,
    now: i64,
) -> Checked {
    if !geo_update::made(dir) {
        return Checked::Failed;
    }
    let path = dir.join(DATABASE);
    if geo.current().await.is_none() && path.is_file() {
        let open = geo_update::open_file(path, GEOLITE2_CITY, updates.min_nodes);
        match geo_update::blocking(open).await {
            Ok(opened) => geo.replace(opened).await,
            // A file that does not open is fetched again.
            Err(error) => tracing::warn!(error, "GeoIP database not loaded"),
        }
    }
    expire(geo, dir, now).await;
    let fetched = fetch(maxmind, updates, "tar.gz.sha256", CHECKSUM_MAX)
        .await
        .and_then(|body| checksum_of(&body));
    let sum = match fetched {
        Ok(sum) => sum,
        Err(error) => {
            tracing::warn!(error, "GeoIP database not downloaded");
            return Checked::Failed;
        }
    };
    let have = fs::read_to_string(dir.join(CHECKSUM)).unwrap_or_default();
    if geo.current().await.is_some() && have == sum {
        return Checked::Current;
    }
    let archive = fetch(maxmind, updates, "tar.gz", updates.max_download)
        .await
        .and_then(|body| matching(body, &sum));
    let body = match archive {
        Ok(body) => body,
        Err(error) => {
            tracing::warn!(error, "GeoIP database not downloaded");
            return Checked::Failed;
        }
    };
    // Without its checksum a file is fetched again at the next look, so a
    // failure from here on cannot leave a stale file looking current.
    let _ = fs::remove_file(dir.join(CHECKSUM));
    let max = updates.max_database;
    let write = move |file: &mut fs::File| {
        let tar =
            flate2::read::GzDecoder::new(body.as_ref()).take(max.saturating_add(ARCHIVE_EXTRA));
        geolite2_city_from_tar(tar, file, max).map(|_| ())
    };
    let target = dir.join(DATABASE);
    let install = geo_update::install(target, GEOLITE2_CITY, updates.clone(), write);
    match geo_update::blocking(install).await {
        Ok(installed) => {
            geo.replace(installed).await;
            let _ = fs::write(dir.join(CHECKSUM), &sum);
            tracing::info!(checksum = sum, "GeoIP database updated");
            Checked::Fetched
        }
        Err(error) => {
            tracing::warn!(error, "GeoIP database not updated");
            Checked::Failed
        }
    }
}

/// Takes the database in use out of use and deletes its file once it was
/// built more than [`KEEP_SECS`] before `now`.
async fn expire(geo: &GeoIp, dir: &Path, now: i64) {
    let Some(current) = geo.current().await else {
        return;
    };
    let age = u64::try_from(now)
        .unwrap_or_default()
        .saturating_sub(current.built());
    if age > KEEP_SECS {
        geo.clear().await;
        remove(dir);
        tracing::warn!(
            "GeoIP database deleted: MaxMind's licence allows a GeoLite2 file for 30 days after a newer one"
        );
    }
}

/// Deletes the GeoLite2 files in `dir`, if any.
pub(crate) fn remove(dir: &Path) {
    for name in [DATABASE, CHECKSUM] {
        let _ = fs::remove_file(dir.join(name));
    }
}

/// Fetches one of MaxMind's files, at most `max` bytes. The error names
/// what MaxMind answered and never holds the license key.
async fn fetch(
    maxmind: &MaxMind,
    updates: &GeoipUpdates,
    suffix: &str,
    max: usize,
) -> Result<Bytes, String> {
    let credentials = format!("{}:{}", maxmind.account_id, maxmind.license_key.expose());
    let basic = format!(
        "Basic {}",
        data_encoding::BASE64.encode(credentials.as_bytes())
    );
    let request = HeaderValue::try_from(basic)
        .map_err(outbound::fail)
        .and_then(|mut basic| {
            basic.set_sensitive(true);
            Request::get(format!("{}?suffix={suffix}", updates.maxmind_url))
                .header(USER_AGENT, outbound::AGENT)
                .header(AUTHORIZATION, basic)
                .body(Full::default())
                .map_err(outbound::fail)
        })?;
    outbound::fetch_via(request, &updates.maxmind_storage, TIMEOUT, max)
        .await?
        .map_err(refused)
}

/// What a status MaxMind answered means.
fn refused(status: StatusCode) -> String {
    match status {
        StatusCode::UNAUTHORIZED => "MaxMind refused the account ID or license key".into(),
        StatusCode::TOO_MANY_REQUESTS => "MaxMind's daily download limit is reached".into(),
        _ => format!("MaxMind answered {status}"),
    }
}

/// The SHA-256 a checksum file names, in lower case: its first word,
/// as `sha256sum` writes it.
pub(crate) fn checksum_of(body: &[u8]) -> Result<String, String> {
    std::str::from_utf8(body)
        .ok()
        .and_then(|text| text.split_whitespace().next())
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or("MaxMind's checksum file holds no SHA-256".into())
}

/// `body` when its SHA-256 is `sum`.
fn matching(body: Bytes, sum: &str) -> Result<Bytes, String> {
    if data_encoding::HEXLOWER.encode(&Sha256::digest(&body)) == sum {
        Ok(body)
    } else {
        Err("the archive does not match MaxMind's checksum".into())
    }
}
