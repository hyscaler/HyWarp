// SPDX-License-Identifier: AGPL-3.0-or-later

//! The country and city of an address, read from the GeoIP database an
//! administrator names in `GEOIP_DATABASE`
//! (docs/adr/0022-detailed-analytics.md).
//!
//! The file is in MaxMind's MMDB format with the GeoLite2 layout
//! (`country.iso_code`, `city.names.en`), which DB-IP's free databases
//! share. It is read into memory once, when the server starts, so a lookup
//! touches no disk and no network. HyWarp ships no database.

use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;

use hywarp_config::Config;
use serde::Deserialize;

/// Longest city name kept, in characters.
pub const CITY_MAX: usize = 100;

/// An open GeoIP database.
pub struct Geo {
    reader: maxminddb::Reader<Vec<u8>>,
}

impl std::fmt::Debug for Geo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Geo")
    }
}

/// Where an address is. Both are empty when the database does not know.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// ISO 3166-1 alpha-2, upper case.
    pub country: String,
    /// The city's English name.
    pub city: String,
}

/// The parts of a GeoLite2 record that are read.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Record {
    country: Country,
    city: City,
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
        Place {
            country: country_code(&record.country.iso_code),
            city: city_name(&record.city.names.en),
        }
    }
}
