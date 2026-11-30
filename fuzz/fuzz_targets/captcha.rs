// SPDX-License-Identifier: AGPL-3.0-or-later
//! A CAPTCHA provider's answer to a token check: bytes from the network.
//! Never panic, and only a JSON object is ever a verdict.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some(verdict) = hywarp_http::captcha::parse_verdict(data) {
        let first = data.iter().find(|byte| !byte.is_ascii_whitespace());
        assert_eq!(first, Some(&b'{'));
        let _ = hywarp_http::captcha::refusal(&verdict.error_codes);
    }
});
