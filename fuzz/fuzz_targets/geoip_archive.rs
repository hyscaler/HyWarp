// SPDX-License-Identifier: AGPL-3.0-or-later
//! MaxMind's GeoLite2 City archive, as tar after decompression: never a
//! panic, and an accepted archive gives at most the cap, exactly the bytes
//! it says it wrote.
#![no_main]

use hywarp_http::geolite2_city_from_tar;
use libfuzzer_sys::fuzz_target;

const MAX: u64 = 4096;

fuzz_target!(|data: &[u8]| {
    let mut out = Vec::new();
    if let Ok(size) = geolite2_city_from_tar(data, &mut out, MAX) {
        assert!(size <= MAX);
        assert_eq!(size, out.len() as u64);
    }
});
