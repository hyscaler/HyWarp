// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tag names from users: never a panic, an accepted name is trimmed, short
//! and free of control characters, and checking it again changes nothing.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(name) = hywarp_links::check_tag(text) {
        assert!(!name.is_empty() && name.chars().count() <= hywarp_links::TAG_MAX);
        assert!(!name.chars().any(char::is_control));
        assert_eq!(hywarp_links::check_tag(&name).as_deref(), Ok(name.as_str()));
    }
    let names: Vec<String> = text.split(',').map(str::to_string).collect();
    if let Ok(checked) = hywarp_links::check_tags(&names) {
        assert!(checked.len() <= hywarp_links::TAGS_PER_LINK_MAX);
        assert_eq!(hywarp_links::check_tags(&checked), Ok(checked.clone()));
    }
});
