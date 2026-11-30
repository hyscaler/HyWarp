// SPDX-License-Identifier: AGPL-3.0-or-later
//! Short link slugs and target URLs from users: never a panic, and every
//! accepted target is a valid `Location` header.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(slug) = hywarp_links::check_slug(text) {
        assert_eq!(
            hywarp_links::check_slug(&slug).as_deref(),
            Ok(slug.as_str())
        );
    }
    let (own, target) = text.split_once('\n').unwrap_or(("hywarp.example", text));
    if let Ok(url) = hywarp_links::check_target(target, &[own]) {
        assert!(url.len() <= hywarp_links::TARGET_MAX);
        assert!(axum::http::HeaderValue::from_str(&url).is_ok(), "{url:?}");
        assert_eq!(
            hywarp_links::check_target(&url, &[own]).as_deref(),
            Ok(url.as_str())
        );
    }
    let _ = hywarp_links::public_host(text);
});
