// SPDX-License-Identifier: AGPL-3.0-or-later
//! `Sec-CH-UA-Mobile` and `User-Agent` headers from visitors, which decide
//! what a mobile-only link answers: never a panic, a program is never taken
//! for a phone, a hint of `?1` settles it for a browser, and case does not
//! change the answer.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let (hint, agent) = match text.split_once('\n') {
        Some((hint, agent)) => (Some(hint), agent),
        None => (None, text),
    };
    let mobile = hywarp_links::is_mobile(hint, Some(agent));
    assert!(!hywarp_links::is_mobile(hint, None));
    if hywarp_links::is_bot(agent) {
        assert!(!mobile, "{agent:?}");
        assert!(
            !hywarp_links::is_mobile(Some("?1"), Some(agent)),
            "{agent:?}"
        );
    } else {
        assert!(
            hywarp_links::is_mobile(Some("?1"), Some(agent)),
            "{agent:?}"
        );
        // Any hint but `?1` leaves the answer to the agent.
        if hint.is_none_or(|hint| hint.trim() != "?1") {
            assert_eq!(
                mobile,
                hywarp_links::is_mobile(None, Some(agent)),
                "{agent:?}"
            );
        }
    }
    assert_eq!(
        mobile,
        hywarp_links::is_mobile(hint, Some(&agent.to_ascii_uppercase())),
        "{agent:?}"
    );
});
