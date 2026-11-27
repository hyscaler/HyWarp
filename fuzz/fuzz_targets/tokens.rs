// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tokens from cookies and headers, and stored password hashes: comparing
//! and checking them never panics.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str)| {
    let (a, b) = input;
    assert_eq!(hywarp_auth::secrets_match(a, b), a == b);
    assert_eq!(hywarp_auth::token_hash(a).len(), 64);
    // Hashes with expensive parameters would only test Argon2's speed.
    if !a.contains("m=") {
        let _ = hywarp_auth::verify_password(a, b);
    }
});
