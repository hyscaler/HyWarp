// SPDX-License-Identifier: AGPL-3.0-or-later
//! Setup wizard and account answers: any text a browser or terminal sends.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str, &str, i64, bool)| {
    let (a, b, c, port, proxy) = input;
    if let Ok(email) = hywarp_setup::check_email(a) {
        assert_eq!(email, email.trim().to_lowercase());
    }
    let _ = hywarp_setup::check_name(a);
    let _ = hywarp_setup::check_server(a, b, port, proxy);
    let _ = hywarp_auth::check_password_policy(c);
});
