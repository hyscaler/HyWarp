// SPDX-License-Identifier: AGPL-3.0-or-later

//! MaxMind's GeoLite2 City, against local stand-ins for MaxMind's download
//! server and the storage it redirects to: no test reaches the internet.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hywarp_config::{MaxMind, Secret};
use sha2::{Digest, Sha256};

use super::geo_archive::{entry, file, folder, maxmind_tar, tar};
use crate::geo_maxmind::{KEEP_SECS, check, checksum_of};
use crate::geo_update::Checked;
use crate::{GeoIp, GeoipUpdates, Ready, Runtime, update_geoip};

const ACCOUNT: &str = "123456";
const KEY: &str = "Ab12Cd_s3cretLicenseKey_mmk";

/// What the stand-ins answer, and what they were asked.
struct Served {
    /// The account and key MaxMind accepts.
    basic: String,
    archive: Vec<u8>,
    checksum: Vec<u8>,
    /// MaxMind answers this instead of a redirect.
    status: Option<StatusCode>,
    /// MaxMind redirects here instead of to the storage.
    location: Option<String>,
    /// The storage answers this instead of the file.
    storage_status: Option<StatusCode>,
    storage: String,
    /// `maxmind <suffix>` and `storage <suffix>`, in order.
    asked: Vec<String>,
    /// Headers the storage was sent that it must never see.
    leaked: Vec<String>,
    agents: Vec<String>,
}

type Shared = Arc<StdMutex<Served>>;

async fn maxmind(
    State(served): State<Shared>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let mut served = served.lock().unwrap();
    let suffix = query.get("suffix").cloned().unwrap_or_default();
    served.asked.push(format!("maxmind {suffix}"));
    let agent = headers
        .get(header::USER_AGENT)
        .map(|v| v.to_str().unwrap().to_string());
    served.agents.push(agent.unwrap_or_default());
    let auth = headers
        .get(header::AUTHORIZATION)
        .map(|v| v.to_str().unwrap().to_string());
    if auth.as_deref() != Some(served.basic.as_str()) {
        return (
            StatusCode::UNAUTHORIZED,
            "Invalid account ID or license key",
        )
            .into_response();
    }
    if let Some(status) = served.status {
        return status.into_response();
    }
    let location = served.location.clone().unwrap_or(format!(
        "{}/GeoLite2-City_20261128.{suffix}?X-Amz-Signature=signed",
        served.storage
    ));
    (StatusCode::FOUND, [(header::LOCATION, location)]).into_response()
}

async fn storage(
    State(served): State<Shared>,
    UrlPath(name): UrlPath<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let mut served = served.lock().unwrap();
    let suffix = name
        .split_once('.')
        .map(|(_, s)| s.to_string())
        .unwrap_or_default();
    served.asked.push(format!("storage {suffix}"));
    assert_eq!(
        query.get("X-Amz-Signature").map(String::as_str),
        Some("signed")
    );
    for leak in [header::AUTHORIZATION, header::COOKIE] {
        if headers.contains_key(&leak) {
            served.leaked.push(leak.to_string());
        }
    }
    if let Some(status) = served.storage_status {
        return status.into_response();
    }
    match suffix.as_str() {
        "tar.gz" => served.archive.clone().into_response(),
        "tar.gz.sha256" => served.checksum.clone().into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn serve(app: axum::Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// A GeoLite2 City archive of a database built at `built`.
fn archive(built: i64) -> Vec<u8> {
    gzip(&maxmind_tar(&crate::testkit::geolite2_city_database(
        built as u64,
    )))
}

fn sha256(data: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(data))
}

/// MaxMind publishes `archive`, with its checksum file.
fn publish(served: &Shared, archive: Vec<u8>) {
    let mut served = served.lock().unwrap();
    served.checksum = format!("{}  GeoLite2-City_20261128.tar.gz\n", sha256(&archive)).into_bytes();
    served.archive = archive;
}

/// The stand-ins, the settings that point at them, and the account.
async fn stand_ins() -> (GeoipUpdates, Shared, MaxMind) {
    let served = Shared::new(StdMutex::new(Served {
        basic: format!(
            "Basic {}",
            data_encoding::BASE64.encode(format!("{ACCOUNT}:{KEY}").as_bytes())
        ),
        archive: Vec::new(),
        checksum: Vec::new(),
        status: None,
        location: None,
        storage_status: None,
        storage: String::new(),
        asked: Vec::new(),
        leaked: Vec::new(),
        agents: Vec::new(),
    }));
    let download = serve(
        axum::Router::new()
            .route(
                "/geoip/databases/GeoLite2-City/download",
                axum::routing::get(maxmind),
            )
            .with_state(served.clone()),
    )
    .await;
    let bucket = serve(
        axum::Router::new()
            .route("/{name}", axum::routing::get(storage))
            .with_state(served.clone()),
    )
    .await;
    served.lock().unwrap().storage = bucket.clone();
    let updates = GeoipUpdates {
        url: "http://127.0.0.1:1/".into(),
        maxmind_url: format!("{download}/geoip/databases/GeoLite2-City/download"),
        maxmind_storage: bucket,
        check: Duration::from_secs(86_400),
        retry: Duration::from_secs(3_600),
        max_download: 1 << 20,
        max_database: 1 << 20,
        min_nodes: 10,
    };
    let account = MaxMind {
        account_id: ACCOUNT.into(),
        license_key: Secret::new(KEY),
    };
    (updates, served, account)
}

fn asked(served: &Shared) -> Vec<String> {
    std::mem::take(&mut served.lock().unwrap().asked)
}

fn at(date: &str) -> i64 {
    hywarp_links::parse_utc(date).unwrap()
}

fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

const INSTALLED: [&str; 2] = ["GeoLite2-City.mmdb", "GeoLite2-City.sha256"];

/// Everything the server logs while the guard lives, as text.
#[derive(Clone, Default)]
struct Logs(Arc<StdMutex<Vec<u8>>>);

impl std::io::Write for Logs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Logs {
    type Writer = Logs;

    fn make_writer(&'a self) -> Logs {
        self.clone()
    }
}

impl Logs {
    fn capture() -> (Logs, tracing::subscriber::DefaultGuard) {
        let logs = Logs::default();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::TRACE)
            .finish();
        (logs, tracing::subscriber::set_default(subscriber))
    }

    /// The text logged since the last call.
    fn take(&self) -> String {
        String::from_utf8(std::mem::take(&mut *self.0.lock().unwrap())).unwrap()
    }
}

#[tokio::test]
async fn geolite2_is_fetched_through_one_redirect_and_kept_current() {
    let (logs, _guard) = Logs::capture();
    let (updates, served, account) = stand_ins().await;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("data/geoip");
    let now = at("2026-12-10");
    publish(&served, archive(now - 86_400));
    // DB-IP's files from before the account was configured go once
    // GeoLite2 is in place.
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dbip-city-lite-2026-11.mmdb"), b"old").unwrap();
    let geo = GeoIp::new(None, true);
    assert_eq!(
        check(&geo, &dir, &account, &updates, now).await,
        Checked::Fetched
    );
    assert_eq!(
        asked(&served),
        [
            "maxmind tar.gz.sha256",
            "storage tar.gz.sha256",
            "maxmind tar.gz",
            "storage tar.gz"
        ]
    );
    assert_eq!(listing(&dir), INSTALLED);
    let current = geo.current().await.unwrap();
    assert_eq!(
        current.place("203.0.113.5".parse().unwrap()).city,
        "Bhubaneswar"
    );
    assert_eq!(current.attribution(), Some("maxmind"));
    // The country lookup before the brief page reads GeoLite2 as DB-IP's.
    assert_eq!(current.country("203.0.113.5".parse().unwrap()), "IN");
    assert_eq!(current.country("198.51.100.7".parse().unwrap()), "DE");
    assert!(crate::screen_allowed_from(
        &current.country("203.0.113.5".parse().unwrap())
    ));
    assert!(!crate::screen_allowed_from(
        &current.country("198.51.100.7".parse().unwrap())
    ));
    let archive_sum = sha256(&served.lock().unwrap().archive);
    assert_eq!(
        std::fs::read_to_string(dir.join("GeoLite2-City.sha256")).unwrap(),
        archive_sum
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join("GeoLite2-City.mmdb"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    {
        let served = served.lock().unwrap();
        // The storage never sees the credentials; MaxMind sees the program.
        assert!(served.leaked.is_empty(), "{:?}", served.leaked);
        let agent = format!("HyWarp/{}", env!("CARGO_PKG_VERSION"));
        assert!(
            served.agents.iter().all(|a| *a == agent),
            "{:?}",
            served.agents
        );
    }

    // The next day nothing is new: only the checksum is asked for.
    let before = geo.current().await.unwrap();
    let now = now + 86_400;
    assert_eq!(
        check(&geo, &dir, &account, &updates, now).await,
        Checked::Current
    );
    assert_eq!(
        asked(&served),
        ["maxmind tar.gz.sha256", "storage tar.gz.sha256"]
    );
    assert!(Arc::ptr_eq(&before, &geo.current().await.unwrap()));
    // A restart loads the file it has and fetches nothing more.
    let restarted = GeoIp::new(None, true);
    assert_eq!(
        check(&restarted, &dir, &account, &updates, now).await,
        Checked::Current
    );
    assert_eq!(
        asked(&served),
        ["maxmind tar.gz.sha256", "storage tar.gz.sha256"]
    );
    assert!(restarted.current().await.is_some());
    // A new release replaces it.
    publish(&served, archive(now));
    assert_eq!(
        check(&geo, &dir, &account, &updates, now).await,
        Checked::Fetched
    );
    assert!(!Arc::ptr_eq(&before, &geo.current().await.unwrap()));
    assert_eq!(asked(&served).len(), 4);
    assert_eq!(listing(&dir), INSTALLED);
    // A file left corrupt is fetched again though its checksum is current.
    std::fs::write(dir.join("GeoLite2-City.mmdb"), b"junk").unwrap();
    let restarted = GeoIp::new(None, true);
    assert_eq!(
        check(&restarted, &dir, &account, &updates, now).await,
        Checked::Fetched
    );
    assert_eq!(asked(&served).len(), 4);
    // A database of exactly the cap is taken: the text files and headers
    // around it do not count against it.
    let size = crate::testkit::geolite2_city_database(now as u64).len() as u64;
    let exact = GeoipUpdates {
        max_database: size,
        ..updates.clone()
    };
    let other = tempfile::tempdir().unwrap();
    assert_eq!(
        check(&GeoIp::new(None, true), other.path(), &account, &exact, now).await,
        Checked::Fetched
    );
    asked(&served);
    let logged = logs.take();
    assert!(logged.contains("GeoIP database not loaded"), "{logged}");
    assert!(logged.contains("GeoIP database updated"), "{logged}");
    assert!(
        !logged.contains(KEY) && !logged.contains("signed"),
        "{logged}"
    );
}

#[tokio::test]
async fn failures_keep_the_file_in_use_and_never_log_the_key() {
    let (logs, _guard) = Logs::capture();
    let (updates, served, account) = stand_ins().await;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().to_path_buf();
    let now = at("2026-12-10");
    let geo = GeoIp::new(None, true);
    publish(&served, archive(now));
    assert_eq!(
        check(&geo, &dir, &account, &updates, now).await,
        Checked::Fetched
    );
    let in_use = geo.current().await.unwrap();
    let sum = std::fs::read(dir.join("GeoLite2-City.sha256")).unwrap();
    logs.take();
    asked(&served);
    let failed = |message: &'static str| (message, Checked::Failed);
    let kept = async |geo: &GeoIp, message: &str| {
        assert!(
            Arc::ptr_eq(&in_use, &geo.current().await.unwrap()),
            "{message}"
        );
        assert_eq!(listing(&dir), INSTALLED, "{message}");
        assert_eq!(
            std::fs::read(dir.join("GeoLite2-City.sha256")).unwrap(),
            sum
        );
    };

    // A wrong license key: one plain line per attempt, without the key.
    let wrong = MaxMind {
        account_id: ACCOUNT.into(),
        license_key: Secret::new("Wrong_s3cretKey_mmk"),
    };
    assert_eq!(
        check(&geo, &dir, &wrong, &updates, now).await,
        Checked::Failed
    );
    kept(&geo, "wrong key").await;
    let logged = logs.take();
    let refused = "MaxMind refused the account ID or license key";
    assert_eq!(logged.matches(refused).count(), 1, "{logged}");
    assert!(
        !logged.contains("Wrong_s3cretKey_mmk") && !logged.contains(KEY),
        "{logged}"
    );
    assert_eq!(asked(&served), ["maxmind tar.gz.sha256"]);

    // MaxMind's other answers.
    for (status, message) in [
        (
            StatusCode::TOO_MANY_REQUESTS,
            "MaxMind's daily download limit is reached",
        ),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "MaxMind answered 500 Internal Server Error",
        ),
        (StatusCode::OK, "MaxMind's checksum file holds no SHA-256"),
    ] {
        served.lock().unwrap().status = Some(status);
        let checked = check(&geo, &dir, &account, &updates, now).await;
        assert_eq!((message, checked), failed(message));
        kept(&geo, message).await;
        assert!(logs.take().contains(message), "{message}");
    }
    served.lock().unwrap().status = None;

    // Redirects anywhere but the storage, or nowhere.
    let bucket = served.lock().unwrap().storage.clone();
    let elsewhere = bucket.replace("127.0.0.1", "localhost");
    for (location, message) in [
        (
            format!("{elsewhere}/GeoLite2-City.tar.gz?X-Amz-Signature=signed"),
            "the answer redirected to the host 'localhost', not the expected one",
        ),
        (
            format!(
                "https{}/x?X-Amz-Signature=signed",
                bucket.trim_start_matches("http")
            ),
            "the answer redirected to the host '127.0.0.1', not the expected one",
        ),
        (
            "/GeoLite2-City.tar.gz?X-Amz-Signature=signed".to_string(),
            "the answer redirected to the host '', not the expected one",
        ),
        (
            "http://user@127.0.0.1/x?X-Amz-Signature=signed".to_string(),
            "the answer redirected to the host '127.0.0.1', not the expected one",
        ),
        (
            "not a uri".to_string(),
            "the answer redirected without a usable address",
        ),
    ] {
        served.lock().unwrap().location = Some(location);
        let checked = check(&geo, &dir, &account, &updates, now).await;
        assert_eq!((message, checked), failed(message));
        kept(&geo, message).await;
        let logged = logs.take();
        assert!(logged.contains(message), "{logged}");
        assert!(!logged.contains("signed"), "{logged}");
    }
    served.lock().unwrap().location = None;
    // A storage that redirects again, or fails.
    for (status, message) in [
        (StatusCode::FOUND, "MaxMind answered 302 Found"),
        (StatusCode::FORBIDDEN, "MaxMind answered 403 Forbidden"),
    ] {
        served.lock().unwrap().storage_status = Some(status);
        let checked = check(&geo, &dir, &account, &updates, now).await;
        assert_eq!((message, checked), failed(message));
        kept(&geo, message).await;
    }
    served.lock().unwrap().storage_status = None;
    asked(&served);

    // A new release whose archive does not match its checksum, or holds
    // what it must not.
    let built = crate::testkit::geolite2_city_database(now as u64);
    let refused_archives = [
        ("bad checksum", Vec::new()),
        (
            "extra file",
            tar(&[
                folder(),
                file("GeoLite2-City.mmdb", &built),
                entry("evil.sh", b'0', b"x"),
            ]),
        ),
        (
            "dot dot",
            tar(&[
                folder(),
                file("GeoLite2-City.mmdb", &built),
                file("../x", b"x"),
            ]),
        ),
        (
            "link",
            tar(&[
                folder(),
                entry("GeoLite2-City_20261128/GeoLite2-City.mmdb", b'2', b""),
            ]),
        ),
        ("oversized", maxmind_tar(&vec![0; (1 << 20) + 1])),
        (
            "not GeoLite2",
            maxmind_tar(&crate::testkit::dbip_city_database()),
        ),
        ("not an archive", b"<html>busy</html>".to_vec()),
    ];
    for (case, archive) in refused_archives {
        if case == "bad checksum" {
            publish(&served, gzip(&maxmind_tar(&built)));
            served.lock().unwrap().checksum =
                format!("{}  x.tar.gz\n", "ab".repeat(32)).into_bytes();
        } else {
            publish(&served, gzip(&archive));
        }
        assert_eq!(
            check(&geo, &dir, &account, &updates, now).await,
            Checked::Failed,
            "{case}"
        );
        assert!(
            Arc::ptr_eq(&in_use, &geo.current().await.unwrap()),
            "{case}"
        );
        assert!(geo.current().await.is_some(), "{case}");
        assert!(!dir.join("GeoLite2-City.mmdb.part").exists(), "{case}");
        assert!(dir.join("GeoLite2-City.mmdb").is_file(), "{case}");
        let logged = logs.take();
        assert!(!logged.contains(KEY), "{logged}");
        if case == "bad checksum" {
            assert!(logged.contains("the archive does not match MaxMind's checksum"));
        }
    }
    // Larger than the caps: the checksum file and the archive.
    let mut tight = updates.clone();
    tight.max_download = 64;
    publish(&served, archive(now));
    assert_eq!(
        check(&geo, &dir, &account, &tight, now).await,
        Checked::Failed
    );
    served.lock().unwrap().checksum = vec![b'a'; 2048];
    assert_eq!(
        check(&geo, &dir, &account, &updates, now).await,
        Checked::Failed
    );
    // A temporary file that cannot be written.
    publish(&served, archive(now));
    std::fs::create_dir(dir.join("GeoLite2-City.mmdb.part")).unwrap();
    assert_eq!(
        check(&geo, &dir, &account, &updates, now).await,
        Checked::Failed
    );
    assert!(logs.take().contains("GeoIP database not updated"));
    std::fs::remove_dir(dir.join("GeoLite2-City.mmdb.part")).unwrap();
    // MaxMind gone, a storage gone, an address that is none, a folder that
    // cannot be made.
    for broken in [
        GeoipUpdates {
            maxmind_url: "http://127.0.0.1:1/download".into(),
            ..updates.clone()
        },
        GeoipUpdates {
            maxmind_storage: "http://127.0.0.1:1".into(),
            ..updates.clone()
        },
        GeoipUpdates {
            maxmind_url: "http://bad host/download".into(),
            ..updates.clone()
        },
    ] {
        served.lock().unwrap().location =
            Some("http://127.0.0.1:1/GeoLite2-City.tar.gz?X-Amz-Signature=signed".into());
        assert_eq!(
            check(&geo, &dir, &account, &broken, now).await,
            Checked::Failed
        );
    }
    let file = dir.join("a-file");
    std::fs::write(&file, b"").unwrap();
    assert_eq!(
        check(&geo, &file.join("geoip"), &account, &updates, now).await,
        Checked::Failed
    );
    let logged = logs.take();
    assert!(
        !logged.contains(KEY) && !logged.contains("signed"),
        "{logged}"
    );
}

#[tokio::test]
async fn a_file_older_than_30_days_goes() {
    let (updates, served, account) = stand_ins().await;
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().to_path_buf();
    let built = at("2026-11-01");
    publish(&served, archive(built));
    let geo = GeoIp::new(None, true);
    assert_eq!(
        check(&geo, &dir, &account, &updates, built).await,
        Checked::Fetched
    );
    // Thirty days after it was built it is still used.
    let limit = built + KEEP_SECS as i64;
    assert_eq!(
        check(&geo, &dir, &account, &updates, limit).await,
        Checked::Current
    );
    assert!(geo.current().await.is_some());
    // A second later, with MaxMind out of reach, it is out of use and gone.
    served.lock().unwrap().status = Some(StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        check(&geo, &dir, &account, &updates, limit + 1).await,
        Checked::Failed
    );
    assert!(geo.current().await.is_none());
    assert_eq!(listing(&dir), Vec::<String>::new());
    // A restart does not load an old file either, and a new one replaces it.
    served.lock().unwrap().status = None;
    assert_eq!(
        check(&geo, &dir, &account, &updates, built).await,
        Checked::Fetched
    );
    publish(&served, archive(limit));
    let restarted = GeoIp::new(None, true);
    assert_eq!(
        check(&restarted, &dir, &account, &updates, limit + 1).await,
        Checked::Fetched
    );
    assert_eq!(listing(&dir), INSTALLED);
    assert_eq!(asked(&served).len(), 4 + 2 + 1 + 4 + 4);
}

#[test]
fn checksum_files() {
    let sum = "0123456789abcdef".repeat(4);
    for body in [
        format!("{sum}  GeoLite2-City_20261128.tar.gz\n"),
        format!("{sum}\n"),
        format!("  {}  x", sum.to_uppercase()),
    ] {
        assert_eq!(checksum_of(body.as_bytes()), Ok(sum.clone()), "{body}");
    }
    let none = Err("MaxMind's checksum file holds no SHA-256".to_string());
    for body in [
        b"".to_vec(),
        sum.get(..63).unwrap().as_bytes().to_vec(),
        format!("{sum}0").into_bytes(),
        format!("{}g", sum.get(..63).unwrap()).into_bytes(),
        b"\xff\xfe".to_vec(),
    ] {
        assert_eq!(checksum_of(&body), none);
    }
}

#[tokio::test]
async fn the_server_downloads_geolite2_with_an_account() {
    let (updates, served, _) = stand_ins().await;
    publish(&served, archive(at("2026-12-01")));
    let home = tempfile::tempdir().unwrap();
    let t = hywarp_db::testkit::sqlite().await;
    let env: HashMap<String, String> = [
        ("DATABASE_URL", t.database.url().expose()),
        ("ANALYTICS_DETAILED", "true"),
        ("MAXMIND_ACCOUNT_ID", ACCOUNT),
        ("MAXMIND_LICENSE_KEY", KEY),
    ]
    .iter()
    .map(|(key, value)| (key.to_string(), value.to_string()))
    .collect();
    let config = Arc::new(hywarp_config::load(home.path(), &env).unwrap().unwrap());
    let mut runtime = Runtime::system();
    runtime.clock = Arc::new(|| at("2026-12-02"));
    runtime.geoip_updates = updates;
    let geo = Arc::new(GeoIp::new(None, true));
    let ready = Ready {
        db: t.db.clone(),
        config,
        geo: geo.clone(),
    };
    let task = update_geoip(&ready, &runtime).unwrap();
    let waited = tokio::time::timeout(Duration::from_secs(30), async {
        while geo.current().await.is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    task.abort();
    assert!(waited.is_ok(), "the database was never fetched");
    assert_eq!(listing(&home.path().join("data/geoip")), INSTALLED);
    assert!(asked(&served).contains(&"storage tar.gz".to_string()));
}
