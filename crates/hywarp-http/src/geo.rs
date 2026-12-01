// SPDX-License-Identifier: AGPL-3.0-or-later

//! The country and city of an address, read from a GeoIP database: the
//! file an administrator names in `GEOIP_DATABASE`, or DB-IP's free one or
//! MaxMind's GeoLite2 City the server downloads itself (`geo_update`,
//! `geo_maxmind`, docs/adr/0022-detailed-analytics.md).
//!
//! The file is in MaxMind's MMDB format with the GeoLite2 layout
//! (`country.iso_code`, `city.names.en`), which DB-IP's free databases
//! share. It is read into memory, so a lookup touches no disk and no
//! network. HyWarp ships no database.

use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;

use hywarp_config::Config;
use serde::Deserialize;
use tokio::sync::RwLock;

/// Longest city name kept, in characters.
pub const CITY_MAX: usize = 100;

/// Where no visitor gets the brief page under `ANALYTICS_SCREEN=outside-europe`
/// (docs/adr/0022-detailed-analytics.md, amended 2026-12-01): reading the
/// screen size runs a script on the visitor's device, which Art. 5(3) of
/// the ePrivacy Directive allows only with consent. ISO 3166-1 alpha-2, as
/// the GeoIP database names countries.
pub const SCREEN_CONSENT_COUNTRIES: [&str; 44] = [
    // The 27 member states of the European Union.
    "AT", "BE", "BG", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GR", "HR", "HU", "IE", "IT",
    "LT", "LU", "LV", "MT", "NL", "PL", "PT", "RO", "SE", "SI", "SK",
    // Parts of them that GeoIP databases name apart: the Aland Islands
    // (Finland) and the outermost regions of France.
    "AX", "GF", "GP", "MF", "MQ", "RE", "YT",
    // The rest of the European Economic Area, with Svalbard and Jan Mayen
    // (Norway).
    "IS", "LI", "NO", "SJ",
    // The United Kingdom and Switzerland, and the places with data
    // protection laws of their own modelled on the GDPR that GeoIP
    // databases name apart from the United Kingdom.
    "GB", "CH", "GG", "GI", "IM", "JE",
];

/// Whether a visitor from `country`, as the GeoIP database gave it (empty
/// when unknown), may get the brief page under
/// `ANALYTICS_SCREEN=outside-europe`: only from a known country outside
/// [`SCREEN_CONSENT_COUNTRIES`].
pub fn screen_allowed_from(country: &str) -> bool {
    !country.is_empty() && !SCREEN_CONSENT_COUNTRIES.contains(&country)
}

/// An open GeoIP database.
pub struct Geo {
    reader: maxminddb::Reader<Vec<u8>>,
}

impl std::fmt::Debug for Geo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Geo")
    }
}

/// The GeoIP database in use, if any: a downloaded one replaces it while
/// the server runs. A lookup holds the lock only to take a reference, so a
/// replacement never waits for lookups, or they for it, longer than that.
pub struct GeoIp {
    current: RwLock<Option<Arc<Geo>>>,
    downloads: bool,
}

impl std::fmt::Debug for GeoIp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GeoIp")
    }
}

impl GeoIp {
    /// `geo` to start with; `downloads` when the server fetches its own.
    pub fn new(geo: Option<Arc<Geo>>, downloads: bool) -> GeoIp {
        GeoIp {
            current: RwLock::new(geo),
            downloads,
        }
    }

    /// No database, and none downloaded.
    pub fn none() -> GeoIp {
        GeoIp::new(None, false)
    }

    /// The database in use now.
    pub async fn current(&self) -> Option<Arc<Geo>> {
        self.current.read().await.clone()
    }

    /// Puts `geo` in use from the next lookup on.
    pub(crate) async fn replace(&self, geo: Geo) {
        *self.current.write().await = Some(Arc::new(geo));
    }

    /// Takes the database out of use: from the next lookup on no place is
    /// kept.
    pub(crate) async fn clear(&self) {
        *self.current.write().await = None;
    }

    /// Whether the server downloads its database.
    pub fn downloads(&self) -> bool {
        self.downloads
    }
}

/// Where an address is. Both are empty when the database does not know.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// ISO 3166-1 alpha-2, upper case.
    pub country: String,
    /// The city's English name.
    pub city: String,
    /// Its latitude in tenths of a degree, rounded: about 10 km. `None`
    /// when the record has no position.
    pub lat_tenths: Option<i64>,
    /// Its longitude in tenths of a degree, rounded.
    pub lon_tenths: Option<i64>,
}

/// The parts of a GeoLite2 record that are read.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Record {
    country: Country,
    city: City,
    location: Location,
}

/// The country of a GeoLite2 record, read alone.
#[derive(Default, Deserialize)]
#[serde(default)]
struct CountryRecord {
    country: Country,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Location {
    latitude: Option<f64>,
    longitude: Option<f64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Country {
    iso_code: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct City {
    names: Names,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Names {
    en: String,
}

/// A country code as it is kept: two ASCII letters in upper case, or
/// nothing.
pub(crate) fn country_code(code: &str) -> String {
    if code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic()) {
        code.to_ascii_uppercase()
    } else {
        String::new()
    }
}

/// A position as it is kept: both coordinates in tenths of a degree,
/// rounded, or neither when one is missing or out of range.
pub(crate) fn tenths(latitude: Option<f64>, longitude: Option<f64>) -> (Option<i64>, Option<i64>) {
    match (latitude, longitude) {
        (Some(lat), Some(lon)) if lat.abs() <= 90.0 && lon.abs() <= 180.0 => (
            Some((lat * 10.0).round() as i64),
            Some((lon * 10.0).round() as i64),
        ),
        _ => (None, None),
    }
}

/// A city name as it is kept: without control characters, trimmed, at most
/// [`CITY_MAX`] characters.
pub(crate) fn city_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    clean.trim().chars().take(CITY_MAX).collect()
}

impl Geo {
    /// Reads the database at `path` into memory.
    pub fn open(path: &Path) -> Result<Geo, String> {
        maxminddb::Reader::open_readfile(path)
            .map(|reader| Geo { reader })
            .map_err(|err| {
                format!(
                    "GEOIP_DATABASE: {} cannot be read as an MMDB database: {err}.",
                    path.display()
                )
            })
    }

    /// The database `config` names, opened, or `None` without one.
    pub fn configured(config: &Config) -> Result<Option<Arc<Geo>>, String> {
        config
            .analytics
            .geoip_database
            .as_deref()
            .map(|path| Geo::open(path).map(Arc::new))
            .transpose()
    }

    /// What kind of database this is, as its own metadata says.
    pub fn kind(&self) -> &str {
        &self.reader.metadata().database_type
    }

    /// The nodes of its search tree: millions in a real city database.
    pub(crate) fn nodes(&self) -> u32 {
        self.reader.metadata().node_count
    }

    /// When it was built, in Unix seconds, as its metadata says.
    pub(crate) fn built(&self) -> u64 {
        self.reader.metadata().build_epoch
    }

    /// The credit its licence asks for wherever its places show:
    /// `db-ip` for DB-IP's (CC BY 4.0), `maxmind` for MaxMind's GeoLite
    /// (GeoLite End User License Agreement), else none.
    pub fn attribution(&self) -> Option<&'static str> {
        let kind = self.kind();
        if kind.starts_with("DBIP-") {
            Some("db-ip")
        } else if kind.starts_with("GeoLite") {
            Some("maxmind")
        } else {
            None
        }
    }

    /// The country of `ip` alone, as [`Geo::place`] would give it: empty
    /// when unknown. Only the country of the record is decoded, since the
    /// redirect waits for this one.
    pub fn country(&self, ip: IpAddr) -> String {
        let record = self
            .reader
            .lookup(ip)
            .and_then(|found| found.decode::<CountryRecord>())
            .ok()
            .flatten()
            .unwrap_or_default();
        country_code(&record.country.iso_code)
    }

    /// Where `ip` is. An address the database does not know, or a record it
    /// cannot read, is nowhere.
    pub fn place(&self, ip: IpAddr) -> Place {
        let record = self
            .reader
            .lookup(ip)
            .and_then(|found| found.decode::<Record>())
            .ok()
            .flatten()
            .unwrap_or_default();
        let (lat_tenths, lon_tenths) = tenths(record.location.latitude, record.location.longitude);
        Place {
            country: country_code(&record.country.iso_code),
            city: city_name(&record.city.names.en),
            lat_tenths,
            lon_tenths,
        }
    }
}
