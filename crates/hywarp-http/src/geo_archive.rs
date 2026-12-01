// SPDX-License-Identifier: AGPL-3.0-or-later

//! The one file HyWarp takes from MaxMind's GeoLite2 City archive
//! (docs/adr/0022-detailed-analytics.md).
//!
//! The archive is a tar file of one dated folder,
//! `GeoLite2-City_YYYYMMDD/`, holding `GeoLite2-City.mmdb` and a few text
//! files. Only the database is written, and only to where the caller
//! points; the names in the archive never become paths. Anything else is
//! refused: a second folder, a name with more than one level, `..`, an
//! absolute path, a link, a device, a long name, a bad header checksum or
//! a database larger than the cap. Pax headers are skipped: they carry no
//! entry of their own.

use std::io::{self, Read, Write};

/// What MaxMind calls the database, and the start of its folder's name.
pub const GEOLITE2_CITY: &str = "GeoLite2-City";

/// The size of a tar header and of the blocks the data is padded to.
const BLOCK: u64 = 512;

/// Writes the `GeoLite2-City.mmdb` of the uncompressed tar archive `tar`
/// to `out`, at most `max` bytes, and answers its size. Reading stops at
/// the end of the archive.
pub fn geolite2_city_from_tar(
    mut tar: impl Read,
    out: &mut impl Write,
    max: u64,
) -> Result<u64, String> {
    extract(&mut tar, out, max)
}

/// [`geolite2_city_from_tar`], compiled once.
fn extract(tar: &mut dyn Read, out: &mut dyn Write, max: u64) -> Result<u64, String> {
    let database = format!("{GEOLITE2_CITY}.mmdb");
    let mut folder: Option<String> = None;
    let mut written = None;
    while let Some(header) = next_header(tar)? {
        let size = octal(field(&header, 124, 12)).ok_or("the archive has a bad size field")?;
        let kind = field(&header, 156, 1).first().copied().unwrap_or(0);
        if matches!(kind, b'x' | b'g') {
            skip(tar, padded(size))?;
            continue;
        }
        let name = entry_name(&header)?;
        let (dir, file) = name
            .split_once('/')
            .ok_or("the archive holds a file outside its folder")?;
        if !dated_folder(dir) || folder.get_or_insert_with(|| dir.to_string()).as_str() != dir {
            return Err(
                "the archive holds another folder than one dated GeoLite2-City folder".into(),
            );
        }
        match kind {
            b'5' if file.is_empty() => skip(tar, padded(size))?,
            b'0' | 0 if plain(file) => {
                if file != database {
                    skip(tar, padded(size))?;
                } else if written.is_some() {
                    return Err(format!("the archive holds {database} twice"));
                } else if size > max {
                    return Err(format!("the database is larger than {max} bytes"));
                } else {
                    copy(tar, out, size)?;
                    skip(tar, padded(size) - size)?;
                    written = Some(size);
                }
            }
            _ => {
                return Err(
                    "the archive holds a link, a device or a name that is not plain".into(),
                );
            }
        }
    }
    written.ok_or(format!("the archive holds no {database}"))
}

/// The next header, or `None` at the end: a block of zeros, or no more
/// data where a header would start.
fn next_header(tar: &mut dyn Read) -> Result<Option<[u8; 512]>, String> {
    let mut data = Vec::with_capacity(512);
    Read::take(&mut *tar, BLOCK)
        .read_to_end(&mut data)
        .map_err(fail)?;
    // Nothing left, or zeros: the end. Fewer than 512 bytes otherwise: cut.
    if data.iter().all(|byte| *byte == 0) {
        return Ok(None);
    }
    let header: [u8; 512] = data.as_slice().try_into().map_err(|_| short())?;
    let sum: u64 = header
        .iter()
        .enumerate()
        .map(|(at, byte)| {
            if (148..156).contains(&at) {
                32
            } else {
                u64::from(*byte)
            }
        })
        .sum();
    if octal(field(&header, 148, 8)) != Some(sum) {
        return Err("the archive has a header with a bad checksum".into());
    }
    Ok(Some(header))
}

/// `len` bytes of `header` from `start`.
fn field(header: &[u8; 512], start: usize, len: usize) -> &[u8] {
    header.get(start..start + len).unwrap_or_default()
}

/// A number in octal digits, with spaces before and spaces or zero bytes
/// after. The base-256 form tar uses for sizes over 8 GB is no number.
fn octal(field: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(field).ok()?;
    let digits = text.trim_start_matches(' ').trim_end_matches([' ', '\0']);
    // Octal digits only: `from_str_radix` would also take a leading `+`. It
    // refuses an empty field.
    if !digits.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    u64::from_str_radix(digits, 8).ok()
}

/// The entry's name. A POSIX archive may split a long name in two; such a
/// name is refused, since MaxMind's are short.
fn entry_name(header: &[u8; 512]) -> Result<String, String> {
    let posix = field(header, 257, 8) == b"ustar\x0000".as_slice();
    if posix && field(header, 345, 1) != [0].as_slice() {
        return Err("the archive holds a long name".into());
    }
    let name = field(header, 0, 100);
    let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    std::str::from_utf8(name.get(..end).unwrap_or_default())
        .map(str::to_string)
        .map_err(|_| "the archive holds a name that is not text".to_string())
}

/// `GeoLite2-City_` and a date of eight digits.
fn dated_folder(dir: &str) -> bool {
    dir.strip_prefix(GEOLITE2_CITY)
        .and_then(|rest| rest.strip_prefix('_'))
        .is_some_and(|date| date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()))
}

/// A file name of letters, digits, `.`, `_` and `-`, not starting with a
/// dot: no folder, no `..`.
fn plain(file: &str) -> bool {
    !file.is_empty()
        && !file.starts_with('.')
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `size` rounded up to whole blocks.
fn padded(size: u64) -> u64 {
    size.div_ceil(BLOCK) * BLOCK
}

/// Copies exactly `len` bytes of `tar` to `out`.
fn copy(tar: &mut dyn Read, out: &mut dyn Write, len: u64) -> Result<(), String> {
    let copied = io::copy(&mut Read::take(tar, len), out).map_err(fail)?;
    if copied < len {
        return Err(short());
    }
    Ok(())
}

/// Reads past `len` bytes of `tar`.
fn skip(tar: &mut dyn Read, len: u64) -> Result<(), String> {
    copy(tar, &mut io::sink(), len)
}

fn short() -> String {
    "the archive is cut short".into()
}

fn fail(err: io::Error) -> String {
    err.to_string()
}
