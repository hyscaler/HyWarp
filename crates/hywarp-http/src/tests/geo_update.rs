// SPDX-License-Identifier: AGPL-3.0-or-later

//! The downloaded GeoIP database, against a local stand-in for DB-IP: no
//! test reaches the internet.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;

use crate::geo_update::{Checked, check, delay, months, newest};
use crate::{GeoIp, GeoipUpdates, Ready, Runtime, update_geoip};

/// What the stand-in answers per file name, and the requests it got.
#[derive(Default)]
struct Files {
    answers: HashMap<String, (StatusCode, Vec<u8>)>,
    asked: Vec<(String, String)>,
}

type Shared = Arc<StdMutex<Files>>;

async fn answer(
    State(files): State<Shared>,
    UrlPath(name): UrlPath<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let mut files = files.lock().unwrap();
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    files.asked.push((name.clone(), agent));
    files
        .answers
        .get(&name)
        .cloned()
        .unwrap_or((StatusCode::NOT_FOUND, Vec::new()))
}

/// A stand-in for DB-IP on a free port, and its settings.
async fn dbip() -> (GeoipUpdates, Shared) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/free/", listener.local_addr().unwrap());
    let files = Shared::default();
    let app = axum::Router::new()
        .route("/free/{name}", axum::routing::get(answer))
        .with_state(files.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let updates = GeoipUpdates {
        url,
        maxmind_url: "http://127.0.0.1:1/".into(),
        maxmind_storage: "http://127.0.0.1:1".into(),
        check: Duration::from_secs(86_400),
        retry: Duration::from_secs(3_600),
        max_download: 1 << 20,
        max_database: 1 << 20,
        min_nodes: 10,
    };
    (updates, files)
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// DB-IP publishes `month`'s file with `body`.
fn publish(files: &Shared, month: &str, status: StatusCode, body: Vec<u8>) {
    files
        .lock()
        .unwrap()
        .answers
        .insert(format!("dbip-city-lite-{month}.mmdb.gz"), (status, body));
}

fn good() -> Vec<u8> {
    gzip(&crate::testkit::dbip_city_database())
}

/// The names asked for since the last call.
fn asked(files: &Shared) -> Vec<String> {
    let mut files = files.lock().unwrap();
    files.asked.drain(..).map(|(name, _)| name).collect()
}

fn at(date: &str) -> i64 {
    hywarp_links::parse_utc(date).unwrap()
}

/// The names of the files in `dir`.
fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

async fn city(geo: &GeoIp) -> String {
    let current = geo.current().await.expect("a database in use");
    current.place("203.0.113.5".parse().unwrap()).city
}

#[test]
fn this_month_and_the_last() {
    assert_eq!(months(at("2026-12-01")), ["2026-12", "2026-11"]);
    assert_eq!(months(at("2026-12-31T23:59:59")), ["2026-12", "2026-11"]);
    assert_eq!(months(at("2027-01-01")), ["2027-01", "2026-12"]);
    assert_eq!(months(at("2028-03-01")), ["2028-03", "2028-02"]);
    assert_eq!(months(at("2028-02-29")), ["2028-02", "2028-01"]);
}

#[test]
fn a_failure_waits_longer_each_time_and_never_past_a_day() {
    let updates = GeoipUpdates::standard();
    assert_eq!(updates.url, "https://download.db-ip.com/free/");
    assert_eq!(
        updates.maxmind_url,
        "https://download.maxmind.com/geoip/databases/GeoLite2-City/download"
    );
    assert_eq!(
        updates.maxmind_storage,
        "https://mm-prod-geoip-databases.a2649acb697e2c09b632799562c076f2.r2.cloudflarestorage.com"
    );
    let hours = |failures| delay(failures, &updates).as_secs() / 3_600;
    assert_eq!(
        [0, 1, 2, 3, 4, 5, 6, 40].map(hours),
        [24, 1, 2, 4, 8, 16, 24, 24]
    );
    assert_eq!(delay(u32::MAX, &updates), updates.check);
}

#[test]
fn the_newest_file_is_the_newest_month() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(newest(&dir.path().join("none")), None);
    assert_eq!(newest(dir.path()), None);
    for name in [
        "dbip-city-lite-2026-10.mmdb",
        "dbip-city-lite-2026-11.mmdb",
        "dbip-city-lite-2027-01.mmdb.part",
        "dbip-city-lite-2027-1.mmdb",
        "dbip-city-lite-2027-01.mmdb.gz",
        "other-2027-02.mmdb",
    ] {
        std::fs::write(dir.path().join(name), b"").unwrap();
    }
    assert_eq!(newest(dir.path()), Some("2026-11".to_string()));
}

#[tokio::test]
async fn the_first_download_and_each_new_month() {
    let (updates, files) = dbip().await;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("data/geoip");
    let geo = GeoIp::new(None, true);
    assert_eq!(format!("{geo:?}"), "GeoIp");
    assert!(geo.downloads() && !GeoIp::none().downloads());
    // Early on the first of the month only last month's file is out.
    publish(&files, "2026-11", StatusCode::OK, good());
    let now = at("2026-12-01T00:30");
    assert_eq!(check(&geo, &dir, &updates, now).await, Checked::Fetched);
    assert_eq!(
        asked(&files),
        [
            "dbip-city-lite-2026-12.mmdb.gz",
            "dbip-city-lite-2026-11.mmdb.gz"
        ]
    );
    assert_eq!(listing(&dir), ["dbip-city-lite-2026-11.mmdb"]);
    assert_eq!(city(&geo).await, "Bhubaneswar");
    assert_eq!(geo.current().await.unwrap().attribution(), Some("db-ip"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("dbip-city-lite-2026-11.mmdb")), 0o600);
    }
    // The next day this month's is still not out: nothing to do but
    // delete a GeoLite2 file left from a MaxMind account that was removed.
    for name in ["GeoLite2-City.mmdb", "GeoLite2-City.sha256"] {
        std::fs::write(dir.join(name), b"old").unwrap();
    }
    let now = at("2026-12-02");
    assert_eq!(check(&geo, &dir, &updates, now).await, Checked::Current);
    assert_eq!(asked(&files), ["dbip-city-lite-2026-12.mmdb.gz"]);
    assert_eq!(listing(&dir), ["dbip-city-lite-2026-11.mmdb"]);
    // Once it is, it is fetched once and replaces last month's.
    publish(&files, "2026-12", StatusCode::OK, good());
    let before = geo.current().await.unwrap();
    assert_eq!(check(&geo, &dir, &updates, now).await, Checked::Fetched);
    assert!(!Arc::ptr_eq(&before, &geo.current().await.unwrap()));
    assert_eq!(listing(&dir), ["dbip-city-lite-2026-12.mmdb"]);
    assert_eq!(check(&geo, &dir, &updates, now).await, Checked::Current);
    assert_eq!(asked(&files), ["dbip-city-lite-2026-12.mmdb.gz"]);
    // The request names the program and nothing else.
    publish(&files, "2027-01", StatusCode::OK, good());
    check(&geo, &dir, &updates, at("2027-01-05")).await;
    let agent = files.lock().unwrap().asked[0].1.clone();
    assert_eq!(agent, format!("HyWarp/{}", env!("CARGO_PKG_VERSION")));

    // A restart loads the file it has without asking.
    let restarted = GeoIp::new(None, true);
    let now = at("2027-01-20");
    assert_eq!(
        check(&restarted, &dir, &updates, now).await,
        Checked::Current
    );
    assert_eq!(city(&restarted).await, "Bhubaneswar");
    assert_eq!(asked(&files), ["dbip-city-lite-2027-01.mmdb.gz"]);
}

#[tokio::test]
async fn a_failed_download_keeps_the_file_in_use() {
    let (updates, files) = dbip().await;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().to_path_buf();
    let geo = GeoIp::new(None, true);
    publish(&files, "2026-11", StatusCode::OK, good());
    let now = at("2026-12-10");
    // Neither month is out: nothing to use yet.
    files.lock().unwrap().answers.clear();
    assert_eq!(check(&geo, &dir, &updates, now).await, Checked::Failed);
    assert!(geo.current().await.is_none());
    publish(&files, "2026-11", StatusCode::OK, good());
    assert_eq!(check(&geo, &dir, &updates, now).await, Checked::Fetched);
    let in_use = geo.current().await.unwrap();
    let wrong_kind = gzip(&crate::testkit::city_database());
    let too_large = gzip(&vec![0; (1 << 20) + 1]);
    for (status, body) in [
        // A server error.
        (StatusCode::INTERNAL_SERVER_ERROR, good()),
        // A redirect, which is never followed.
        (StatusCode::FOUND, good()),
        // Not compressed, compressed junk, another kind of database.
        (StatusCode::OK, b"<html>busy</html>".to_vec()),
        (StatusCode::OK, gzip(b"not a database")),
        (StatusCode::OK, wrong_kind),
        // Larger than the caps, compressed and open.
        (StatusCode::OK, vec![0; (1 << 20) + 1]),
        (StatusCode::OK, too_large),
    ] {
        publish(&files, "2026-12", status, body);
        assert_eq!(
            check(&geo, &dir, &updates, now).await,
            Checked::Failed,
            "{status}"
        );
        assert!(Arc::ptr_eq(&in_use, &geo.current().await.unwrap()));
        assert_eq!(listing(&dir), ["dbip-city-lite-2026-11.mmdb"], "{status}");
    }
    // A database with one node fewer than a whole one has, or one byte
    // larger than the cap.
    publish(&files, "2026-12", StatusCode::OK, good());
    let database = crate::testkit::dbip_city_database();
    let written = dir.join("fixture.bin");
    std::fs::write(&written, &database).unwrap();
    let nodes = crate::Geo::open(&written).unwrap().nodes();
    std::fs::remove_file(&written).unwrap();
    let size = database.len() as u64;
    for strict in [
        GeoipUpdates {
            min_nodes: nodes + 1,
            ..updates.clone()
        },
        GeoipUpdates {
            max_database: size - 1,
            ..updates.clone()
        },
    ] {
        assert_eq!(check(&geo, &dir, &strict, now).await, Checked::Failed);
    }
    // At the bounds exactly, it is taken.
    let exact = GeoipUpdates {
        min_nodes: nodes,
        max_database: size,
        ..updates.clone()
    };
    let other = tempfile::tempdir().unwrap();
    let fresh = GeoIp::new(None, true);
    assert_eq!(
        check(&fresh, other.path(), &exact, now).await,
        Checked::Fetched
    );
    // A server that is gone, and an address that is none.
    let gone = GeoipUpdates {
        url: "http://127.0.0.1:1/".into(),
        ..updates.clone()
    };
    assert_eq!(check(&geo, &dir, &gone, now).await, Checked::Failed);
    let bad = GeoipUpdates {
        url: "http://bad host/".into(),
        ..updates.clone()
    };
    assert_eq!(check(&geo, &dir, &bad, now).await, Checked::Failed);
    assert!(Arc::ptr_eq(&in_use, &geo.current().await.unwrap()));
    assert_eq!(listing(&dir), ["dbip-city-lite-2026-11.mmdb"]);
}

#[tokio::test]
async fn files_that_cannot_be_used() {
    let (updates, files) = dbip().await;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().to_path_buf();
    let now = at("2026-12-10");
    publish(&files, "2026-12", StatusCode::OK, good());
    // A file left corrupt on disk is fetched again.
    std::fs::write(dir.join("dbip-city-lite-2026-12.mmdb"), b"junk").unwrap();
    let geo = GeoIp::new(None, true);
    assert_eq!(check(&geo, &dir, &updates, now).await, Checked::Fetched);
    assert_eq!(city(&geo).await, "Bhubaneswar");
    // A temporary file that cannot be written, and a name taken by a
    // folder, fail and leave nothing behind.
    for blocked in [
        "dbip-city-lite-2026-12.mmdb.part/x",
        "dbip-city-lite-2026-12.mmdb/x",
    ] {
        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(other.path().join(blocked)).unwrap();
        let geo = GeoIp::new(None, true);
        assert_eq!(
            check(&geo, other.path(), &updates, now).await,
            Checked::Failed,
            "{blocked}"
        );
        assert!(geo.current().await.is_none());
        assert!(
            !other
                .path()
                .join("dbip-city-lite-2026-12.mmdb.part")
                .is_file(),
            "{blocked}"
        );
    }
    // A folder that cannot be made.
    let file = home.path().join("a-file");
    std::fs::write(&file, b"").unwrap();
    let geo = GeoIp::new(None, true);
    assert_eq!(
        check(&geo, &file.join("geoip"), &updates, now).await,
        Checked::Failed
    );
}

#[tokio::test]
async fn the_server_keeps_it_current_in_the_background() {
    let (updates, files) = dbip().await;
    let home = tempfile::tempdir().unwrap();
    let t = hywarp_db::testkit::sqlite().await;
    let config = |extra: &[(&str, &str)]| {
        let env: HashMap<String, String> = [
            ("DATABASE_URL", t.database.url().expose()),
            ("ANALYTICS_DETAILED", "true"),
        ]
        .iter()
        .chain(extra)
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
        Arc::new(hywarp_config::load(home.path(), &env).unwrap().unwrap())
    };
    let mut runtime = Runtime::system();
    runtime.geoip_updates = GeoipUpdates {
        check: Duration::from_millis(20),
        retry: Duration::from_millis(5),
        ..updates
    };
    // Turned off, or with a file of the administrator's: nothing starts.
    for off in [
        config(&[("GEOIP_DOWNLOAD", "false")]),
        config(&[("GEOIP_DATABASE", "city.mmdb")]),
    ] {
        let ready = Ready {
            db: t.db.clone(),
            config: off,
            geo: Arc::new(GeoIp::none()),
        };
        assert!(update_geoip(&ready, &runtime).is_none());
    }
    assert!(asked(&files).is_empty());
    // On: failures are retried, and the file is fetched once published.
    let geo = Arc::new(GeoIp::new(None, true));
    let ready = Ready {
        db: t.db.clone(),
        config: config(&[]),
        geo: geo.clone(),
    };
    let task = update_geoip(&ready, &runtime).unwrap();
    let waited = tokio::time::timeout(Duration::from_secs(10), async {
        while files.lock().unwrap().asked.len() < 6 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let month = months((runtime.clock)())[0].clone();
        publish(&files, &month, StatusCode::OK, good());
        while geo.current().await.is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // Then it has what is published, and looks without asking.
        asked(&files);
        tokio::time::sleep(Duration::from_millis(60)).await;
    })
    .await;
    task.abort();
    assert!(waited.is_ok(), "the database was never fetched");
    assert!(home.path().join("data/geoip").is_dir());
    assert_eq!(asked(&files), Vec::<String>::new());
}
