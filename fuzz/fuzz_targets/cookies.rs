// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Cookie header: any bytes a client sends.
#![no_main]

use axum::http::{HeaderMap, HeaderValue, header};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(value) = HeaderValue::from_bytes(data) else {
        return;
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::COOKIE, value);
    for name in [hywarp_http::cookies::SESSION, hywarp_http::cookies::SETUP] {
        if let Some(found) = hywarp_http::cookies::get(&headers, name) {
            assert!(!found.contains(';'));
        }
    }
});
