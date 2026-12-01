// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screen size reports, which anyone can post to a server with detailed
//! analytics on: never a panic, and an accepted report is short, carries a
//! token of the right shape and sides within their bounds.
#![no_main]

use hywarp_http::{SCREEN_REPORT_MAX, SCREEN_SIDE_MAX, SCREEN_TOKEN_LEN, parse_screen_report};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some((token, width, height)) = parse_screen_report(data) {
        assert!(data.len() <= SCREEN_REPORT_MAX);
        assert_eq!(token.len(), SCREEN_TOKEN_LEN);
        assert!(
            token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "{token:?}"
        );
        assert!((1..=SCREEN_SIDE_MAX).contains(&width), "{width}");
        assert!((1..=SCREEN_SIDE_MAX).contains(&height), "{height}");
    }
});
