// SPDX-License-Identifier: AGPL-3.0-or-later
//! Organization slugs and names from users: never a panic, an accepted slug
//! is accepted again unchanged, and a slug made from a name is either
//! accepted as it is or refused.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(slug) = hywarp_links::check_organization_slug(text) {
        assert_eq!(
            hywarp_links::check_organization_slug(&slug).as_deref(),
            Ok(slug.as_str())
        );
    }
    let made = hywarp_links::organization_slug_from(text);
    assert!(made.chars().count() <= hywarp_links::ORGANIZATION_SLUG_MAX);
    if let Ok(slug) = hywarp_links::check_organization_slug(&made) {
        assert_eq!(slug, made);
    }
});
