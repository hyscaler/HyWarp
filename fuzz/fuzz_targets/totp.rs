// SPDX-License-Identifier: AGPL-3.0-or-later
//! TOTP: stored secrets and codes typed by users. A code is only ever
//! accepted after the last used step.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str, u64, Option<u64>)| {
    let (secret, code, now, last) = input;
    let Some(secret) = hywarp_auth::totp::decode_secret(secret) else {
        return;
    };
    if let Some(step) = hywarp_auth::totp::verify(&secret, code, now, last) {
        assert!(last.is_none_or(|last| step > last));
    }
});
