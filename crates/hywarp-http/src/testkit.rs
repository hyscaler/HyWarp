// SPDX-License-Identifier: AGPL-3.0-or-later

//! Test support: a small GeoIP database written from scratch, so the tests
//! need no file from MaxMind or DB-IP. Not in release builds.

#![allow(clippy::indexing_slicing)]

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

/// A value of the MMDB data format.
pub enum Value {
    /// A map with string keys.
    Map(Vec<(&'static str, Value)>),
    /// A string of at most 28 bytes.
    Text(&'static str),
    /// A 16-bit number.
    U16(u16),
    /// A 32-bit number.
    U32(u32),
    /// A 64-bit number.
    U64(u64),
    /// A double.
    F64(f64),
    /// An array.
    List(Vec<Value>),
}

/// The control byte of a value of `kind` and `size`, with the second byte
/// that kinds above 7 need.
fn control(kind: u8, size: usize, out: &mut Vec<u8>) {
    assert!(
        size < 29,
        "the fixture writer keeps sizes in the control byte"
    );
    let size = size as u8;
    if kind <= 7 {
        out.push(kind << 5 | size);
    } else {
        out.extend([size, kind - 7]);
    }
}

fn encode(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Map(entries) => {
            control(7, entries.len(), out);
            for (key, value) in entries {
                encode(&Value::Text(key), out);
                encode(value, out);
            }
        }
        Value::Text(text) => {
            control(2, text.len(), out);
            out.extend(text.as_bytes());
        }
        Value::U16(number) => {
            control(5, 2, out);
            out.extend(number.to_be_bytes());
        }
        Value::U32(number) => {
            control(6, 4, out);
            out.extend(number.to_be_bytes());
        }
        Value::U64(number) => {
            control(9, 8, out);
            out.extend(number.to_be_bytes());
        }
        Value::F64(number) => {
            control(3, 8, out);
            out.extend(number.to_be_bytes());
        }
        Value::List(items) => {
            control(11, items.len(), out);
            for item in items {
                encode(item, out);
            }
        }
    }
}

/// One side of a node of the search tree.
#[derive(Clone, Copy)]
enum Branch {
    Nothing,
    Node(usize),
    Data(usize),
}

/// An MMDB database of IPv4 networks, each with its record.
pub fn mmdb(networks: &[(Ipv4Addr, u8, Value)]) -> Vec<u8> {
    mmdb_of("Test-City", networks)
}

/// [`mmdb`], of a `kind` of database.
pub fn mmdb_of(kind: &'static str, networks: &[(Ipv4Addr, u8, Value)]) -> Vec<u8> {
    mmdb_built(kind, 1_700_000_000, networks)
}

/// [`mmdb_of`], built at `epoch` (Unix seconds).
pub fn mmdb_built(kind: &'static str, epoch: u64, networks: &[(Ipv4Addr, u8, Value)]) -> Vec<u8> {
    let mut nodes = vec![[Branch::Nothing; 2]];
    let mut data = Vec::new();
    for (network, length, record) in networks {
        let offset = data.len();
        encode(record, &mut data);
        let bits = u32::from(*network);
        let mut node = 0;
        for depth in 0..*length {
            let side = (bits >> (31 - depth) & 1) as usize;
            if depth + 1 == *length {
                nodes[node][side] = Branch::Data(offset);
            } else if let Branch::Node(next) = nodes[node][side] {
                node = next;
            } else {
                nodes.push([Branch::Nothing; 2]);
                nodes[node][side] = Branch::Node(nodes.len() - 1);
                node = nodes.len() - 1;
            }
        }
    }
    let count = nodes.len();
    let mut out = Vec::new();
    for node in &nodes {
        for branch in node {
            let record = match branch {
                Branch::Nothing => count,
                Branch::Node(next) => *next,
                Branch::Data(offset) => count + 16 + offset,
            };
            out.extend(&(record as u32).to_be_bytes()[1..]);
        }
    }
    out.extend([0; 16]);
    out.extend(data);
    out.extend(b"\xab\xcd\xefMaxMind.com");
    let metadata = Value::Map(vec![
        ("binary_format_major_version", Value::U16(2)),
        ("binary_format_minor_version", Value::U16(0)),
        ("build_epoch", Value::U64(epoch)),
        ("database_type", Value::Text(kind)),
        (
            "description",
            Value::Map(vec![("en", Value::Text("A test database"))]),
        ),
        ("ip_version", Value::U16(4)),
        ("languages", Value::List(vec![Value::Text("en")])),
        ("node_count", Value::U32(count as u32)),
        ("record_size", Value::U16(24)),
    ]);
    encode(&metadata, &mut out);
    out
}

/// A record as GeoLite2 City lays it out.
pub fn place(country: &'static str, city: &'static str) -> Value {
    Value::Map(vec![
        (
            "country",
            Value::Map(vec![("iso_code", Value::Text(country))]),
        ),
        (
            "city",
            Value::Map(vec![("names", Value::Map(vec![("en", Value::Text(city))]))]),
        ),
    ])
}

/// The database the tests use, of the address ranges reserved for
/// documentation: `203.0.113.0/24` is Bhubaneswar in India, with its
/// position,
/// `198.51.100.0/24` a country alone (in lower case), `192.0.2.0/25` a
/// place with a code and a name that must be cleaned, and `192.0.2.128/25`
/// a record that is not a map.
pub fn city_database() -> Vec<u8> {
    mmdb(&city_networks())
}

/// [`city_database`] as DB-IP's city database calls itself.
pub fn dbip_city_database() -> Vec<u8> {
    mmdb_of("DBIP-City-Lite", &city_networks())
}

/// [`city_database`] as MaxMind's GeoLite2 City calls itself, built at
/// `epoch` (Unix seconds).
pub fn geolite2_city_database(epoch: u64) -> Vec<u8> {
    mmdb_built("GeoLite2-City", epoch, &city_networks())
}

fn city_networks() -> Vec<(Ipv4Addr, u8, Value)> {
    let Value::Map(mut bhubaneswar) = place("IN", "Bhubaneswar") else {
        unreachable!()
    };
    bhubaneswar.push((
        "location",
        Value::Map(vec![
            ("latitude", Value::F64(20.2961)),
            ("longitude", Value::F64(85.8245)),
        ]),
    ));
    vec![
        (Ipv4Addr::new(203, 0, 113, 0), 24, Value::Map(bhubaneswar)),
        (
            Ipv4Addr::new(198, 51, 100, 0),
            24,
            Value::Map(vec![(
                "country",
                Value::Map(vec![("iso_code", Value::Text("de"))]),
            )]),
        ),
        (
            Ipv4Addr::new(192, 0, 2, 0),
            25,
            place("Narnia", "  Bad\u{7}Town  "),
        ),
        (
            Ipv4Addr::new(192, 0, 2, 128),
            25,
            Value::Text("not a record"),
        ),
    ]
}

/// Writes [`city_database`] into `dir` and answers its path.
pub fn write_city_database(dir: &Path) -> PathBuf {
    let path = dir.join("city.mmdb");
    std::fs::write(&path, city_database()).unwrap_or_else(|err| unreachable!("{err}"));
    path
}
