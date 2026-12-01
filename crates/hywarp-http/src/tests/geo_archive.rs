// SPDX-License-Identifier: AGPL-3.0-or-later

//! Taking `GeoLite2-City.mmdb` out of MaxMind's archive, and everything
//! else an archive can hold that is refused.

use std::io::Read;

use crate::geolite2_city_from_tar;

const FOLDER: &str = "GeoLite2-City_20261128";

/// A tar header for `name` of `kind` and `size`, in the POSIX format or
/// the GNU one, with its checksum.
pub(crate) fn header(name: &[u8], kind: u8, size: &str, posix: bool) -> [u8; 512] {
    let mut header = [0u8; 512];
    header[..name.len()].copy_from_slice(name);
    header[100..108].copy_from_slice(b"0000644\0");
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    header[124..124 + size.len()].copy_from_slice(size.as_bytes());
    header[136..148].copy_from_slice(b"15000000000\0");
    header[156] = kind;
    header[257..265].copy_from_slice(if posix { b"ustar\x0000" } else { b"ustar  \0" });
    seal(&mut header);
    header
}

/// Writes the header's checksum.
pub(crate) fn seal(header: &mut [u8; 512]) {
    header[148..156].copy_from_slice(b"        ");
    let sum: u32 = header.iter().map(|b| u32::from(*b)).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
}

/// An entry: its header and its data padded to whole blocks.
pub(crate) fn entry(name: &str, kind: u8, data: &[u8]) -> Vec<u8> {
    let mut out = header(
        name.as_bytes(),
        kind,
        &format!("{:011o}", data.len()),
        false,
    )
    .to_vec();
    out.extend(data);
    out.resize(out.len().div_ceil(512) * 512, 0);
    out
}

pub(crate) fn file(name: &str, data: &[u8]) -> Vec<u8> {
    entry(&format!("{FOLDER}/{name}"), b'0', data)
}

pub(crate) fn folder() -> Vec<u8> {
    entry(&format!("{FOLDER}/"), b'5', b"")
}

/// The entries, then the two blocks of zeros that end an archive.
pub(crate) fn tar(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut out = entries.concat();
    out.extend([0; 1024]);
    out
}

/// An archive as MaxMind lays it out, around `database`.
pub(crate) fn maxmind_tar(database: &[u8]) -> Vec<u8> {
    tar(&[
        folder(),
        file(
            "COPYRIGHT.txt",
            b"Database and Contents Copyright (c) MaxMind, Inc.",
        ),
        file("GeoLite2-City.mmdb", database),
        file("LICENSE.txt", b"Use of this MaxMind product is governed by"),
        file("README.txt", b"Latitude and longitude are not precise"),
    ])
}

fn take(archive: &[u8], max: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let size = geolite2_city_from_tar(archive, &mut out, max)?;
    assert_eq!(size, out.len() as u64);
    Ok(out)
}

#[test]
fn the_database_and_nothing_else_is_taken() {
    let database = b"an MMDB file".repeat(100);
    assert_eq!(take(&maxmind_tar(&database), 1 << 20).unwrap(), database);
    // At the cap exactly, and of whole blocks or none.
    let size = database.len() as u64;
    assert_eq!(take(&maxmind_tar(&database), size).unwrap(), database);
    for size in [0, 511, 512, 513, 1024] {
        let data = vec![7; size];
        assert_eq!(take(&maxmind_tar(&data), 4096).unwrap(), data, "{size}");
    }
    // Pax headers are skipped, and an archive may end where a header
    // would start, without its blocks of zeros.
    let pax = entry("PaxHeader/x", b'x', b"30 mtime=1764000000.123456789\n");
    let global = entry("pax_global_header", b'g', b"19 comment=MaxMind\n");
    let archive = [global, folder(), pax, file("GeoLite2-City.mmdb", b"db")].concat();
    assert_eq!(take(&archive, 100).unwrap(), b"db");
    // The folder entry is not needed, and reads in small pieces work.
    let archive = tar(&[file("GeoLite2-City.mmdb", b"db")]);
    let mut out = Vec::new();
    let trickle = Trickle(&archive);
    assert_eq!(geolite2_city_from_tar(trickle, &mut out, 100), Ok(2));
    assert_eq!(out, b"db");
    // A GNU archive may use the field of a POSIX name's prefix.
    let mut gnu = header(
        format!("{FOLDER}/GeoLite2-City.mmdb").as_bytes(),
        b'0',
        "00000000002",
        false,
    );
    gnu[345] = b'1';
    seal(&mut gnu);
    let mut archive = gnu.to_vec();
    archive.extend(b"db");
    archive.resize(1024, 0);
    assert_eq!(take(&tar(&[archive]), 100).unwrap(), b"db");
    // Sizes may be padded with spaces and end in a space or zero byte.
    for size in [" 2", "2 ", "00000000002\0", "  000002   "] {
        let mut archive = header(
            format!("{FOLDER}/GeoLite2-City.mmdb").as_bytes(),
            b'0',
            size,
            true,
        )
        .to_vec();
        archive.extend(b"db");
        archive.resize(1024, 0);
        assert_eq!(take(&tar(&[archive]), 100).unwrap(), b"db", "{size:?}");
    }
}

/// Answers one byte per read.
struct Trickle<'a>(&'a [u8]);

impl Read for Trickle<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match (self.0.split_first(), buf.first_mut()) {
            (Some((byte, rest)), Some(slot)) => {
                *slot = *byte;
                self.0 = rest;
                Ok(1)
            }
            _ => Ok(0),
        }
    }
}

/// Fails every read.
struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("the disk is gone"))
    }
}

#[test]
fn archives_that_are_refused() {
    let db = || file("GeoLite2-City.mmdb", b"db");
    let outside = "the archive holds a file outside its folder";
    let folders = "the archive holds another folder than one dated GeoLite2-City folder";
    let special = "the archive holds a link, a device or a name that is not plain";
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (tar(&[folder()]), "the archive holds no GeoLite2-City.mmdb"),
        (tar(&[]), "the archive holds no GeoLite2-City.mmdb"),
        (
            tar(&[db(), db()]),
            "the archive holds GeoLite2-City.mmdb twice",
        ),
        // A file beside the folder, an absolute path, another folder.
        (tar(&[db(), entry("evil.sh", b'0', b"rm")]), outside),
        (tar(&[entry("/etc/passwd", b'0', b"x"), db()]), folders),
        (
            tar(&[
                db(),
                entry("GeoLite2-City_20261129/GeoLite2-City.mmdb", b'0', b"x"),
            ]),
            folders,
        ),
        (tar(&[entry("../GeoLite2-City.mmdb", b'0', b"x")]), folders),
        (
            tar(&[entry(
                "GeoLite2-City_2026112/GeoLite2-City.mmdb",
                b'0',
                b"x",
            )]),
            folders,
        ),
        (
            tar(&[entry(
                "GeoLite2-City_2026112x/GeoLite2-City.mmdb",
                b'0',
                b"x",
            )]),
            folders,
        ),
        (
            tar(&[entry(
                "GeoLite2-City_202611281/GeoLite2-City.mmdb",
                b'0',
                b"x",
            )]),
            folders,
        ),
        (
            tar(&[entry(
                "GeoLite2-City20261128/GeoLite2-City.mmdb",
                b'0',
                b"x",
            )]),
            folders,
        ),
        (
            tar(&[entry(
                "GeoLite2-Country_20261128/GeoLite2-Country.mmdb",
                b'0',
                b"x",
            )]),
            folders,
        ),
        // A path out of the folder, or deeper into it.
        (tar(&[db(), file("../../etc/cron.d/x", b"x")]), special),
        (tar(&[file("sub/GeoLite2-City.mmdb", b"db")]), special),
        (tar(&[entry(&format!("{FOLDER}/sub/"), b'5', b"")]), special),
        (tar(&[db(), file(".hidden", b"x")]), special),
        (tar(&[db(), file("read me.txt", b"x")]), special),
        (tar(&[db(), file("", b"")]), special),
        // Links, devices and long names, whatever they are called.
        (
            tar(&[entry(&format!("{FOLDER}/GeoLite2-City.mmdb"), b'2', b"")]),
            special,
        ),
        (
            tar(&[entry(&format!("{FOLDER}/GeoLite2-City.mmdb"), b'1', b"")]),
            special,
        ),
        (
            tar(&[entry(&format!("{FOLDER}/README.txt"), b'3', b"")]),
            special,
        ),
        (tar(&[entry(&format!("{FOLDER}/fifo"), b'6', b"")]), special),
        (
            tar(&[entry(&format!("{FOLDER}/././@LongLink"), b'L', b"x")]),
            special,
        ),
        // Larger than the cap.
        (
            tar(&[file("GeoLite2-City.mmdb", &[0; 101])]),
            "the database is larger than 100 bytes",
        ),
    ];
    for (archive, message) in cases {
        assert_eq!(take(&archive, 100), Err(message.to_string()), "{message}");
    }
    let short = "the archive is cut short";
    let whole = tar(&[db(), file("LICENSE.txt", b"text")]);
    for cut in [100, 512 + 1, 512 + 100, 1024 + 100, 1024 + 512 + 2] {
        let archive = whole.get(..cut).unwrap();
        assert_eq!(take(archive, 100), Err(short.to_string()), "{cut}");
    }
    assert_eq!(take(&whole, 100).unwrap(), b"db");
    // A pax header or a folder entry whose data is cut short.
    let pax = entry("PaxHeader/x", b'x', b"30 mtime=1764000000.123456789\n");
    let folder_data = entry(&format!("{FOLDER}/"), b'5', b"x");
    for whole in [pax, folder_data] {
        let archive = whole.get(..520).unwrap();
        assert_eq!(take(archive, 100), Err(short.to_string()));
    }
    // A reader that fails in the middle of the database.
    let mut out = Vec::new();
    let failing = std::io::Read::chain(whole.get(..513).unwrap(), Broken);
    assert_eq!(
        geolite2_city_from_tar(failing, &mut out, 100),
        Err("the disk is gone".to_string())
    );
}

#[test]
fn headers_that_are_refused() {
    let name = format!("{FOLDER}/GeoLite2-City.mmdb");
    let with = |header: [u8; 512]| {
        let mut archive = header.to_vec();
        archive.extend(b"db");
        archive.resize(1024, 0);
        tar(&[archive])
    };
    let bad_size = "the archive has a bad size field";
    for size in ["", "    ", "0000000000x", "8", "-1", "+2", "\u{ff}"] {
        let archive = with(header(name.as_bytes(), b'0', size, false));
        assert_eq!(take(&archive, 100), Err(bad_size.to_string()), "{size:?}");
    }
    let mut base_256 = header(name.as_bytes(), b'0', "", false);
    base_256[124] = 0x80;
    base_256[135] = 2;
    seal(&mut base_256);
    assert_eq!(take(&with(base_256), 100), Err(bad_size.to_string()));
    // A checksum one off, missing or not a number.
    let checksum = "the archive has a header with a bad checksum";
    let mut off = header(name.as_bytes(), b'0', "2", false);
    off[0] = b'g';
    assert_eq!(take(&with(off), 100), Err(checksum.to_string()));
    for field in [*b"        ", *b"zzzzzz\0 "] {
        let mut missing = header(name.as_bytes(), b'0', "2", false);
        missing[148..156].copy_from_slice(&field);
        assert_eq!(take(&with(missing), 100), Err(checksum.to_string()));
    }
    // A POSIX name split in two, and a name that is not text.
    let mut long = header(name.as_bytes(), b'0', "2", true);
    long[345] = b'x';
    seal(&mut long);
    assert_eq!(
        take(&with(long), 100),
        Err("the archive holds a long name".to_string())
    );
    let mut bytes = format!("{FOLDER}/").into_bytes();
    bytes.extend(b"\xff.mmdb");
    let archive = with(header(&bytes, b'0', "2", false));
    assert_eq!(
        take(&archive, 100),
        Err("the archive holds a name that is not text".to_string())
    );
    // A name of the whole 100 bytes, with no zero byte to end it.
    let full = format!("{FOLDER}/{}", "a".repeat(100 - FOLDER.len() - 1));
    let archive = tar(&[db_named(&full), file("GeoLite2-City.mmdb", b"db")]);
    assert_eq!(take(&archive, 100).unwrap(), b"db");
    // A reader that fails.
    let mut out = Vec::new();
    assert_eq!(
        geolite2_city_from_tar(Broken, &mut out, 100),
        Err("the disk is gone".to_string())
    );
}

fn db_named(name: &str) -> Vec<u8> {
    entry(name, b'0', b"text")
}
