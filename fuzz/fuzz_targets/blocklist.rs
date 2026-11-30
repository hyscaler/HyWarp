// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocked host patterns from site admins and the targets they are matched
//! against: never a panic, every accepted pattern is a stable lower-case
//! ASCII host name, and it blocks itself and its subdomains only.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let (pattern, target) = text.split_once('\n').unwrap_or((text, text));
    if let Ok(host) = hywarp_links::check_host_pattern(pattern) {
        assert!(host.len() <= hywarp_links::HOST_MAX);
        assert!(
            host.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        );
        assert_eq!(
            hywarp_links::check_host_pattern(&host).as_deref(),
            Ok(host.as_str())
        );
        let list = hywarp_links::Blocklist::new([&host]);
        assert!(list.blocks_host(&host));
        assert!(list.blocks_host(&format!("a.{host}")));
        assert!(list.blocks(&format!("https://x.{host}:8443/p")));
        assert!(!list.blocks_host(&format!("a{host}")));
    }
    let list = hywarp_links::Blocklist::new(pattern.lines());
    let _ = list.blocks(target);
    let _ = hywarp_links::target_host(target);
});
