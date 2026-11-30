// SPDX-License-Identifier: AGPL-3.0-or-later
//! `Referer` and `User-Agent` headers from visitors: never a panic, and an
//! accepted referrer host is a short, lower-case host name that is stable
//! when parsed again.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let (own, referrer) = text.split_once('\n').unwrap_or(("hywarp.example", text));
    if let Some(host) = hywarp_links::referrer_host(referrer, own) {
        assert!(
            !host.is_empty() && host.len() <= hywarp_links::HOST_MAX,
            "{host:?}"
        );
        assert!(
            host.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.'),
            "{host:?}"
        );
        let url = format!("https://{host}/");
        assert_eq!(
            hywarp_links::referrer_host(&url, own).as_deref(),
            Some(host.as_str())
        );
    }
    let _ = hywarp_links::is_bot(text);
    let day = data.iter().fold(0i64, |acc, byte| {
        acc.wrapping_mul(257).wrapping_add(i64::from(*byte))
    });
    let _ = hywarp_links::day_label(day);
});
