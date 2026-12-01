// SPDX-License-Identifier: AGPL-3.0-or-later
//! Request paths for the public folder (ADR 0027): never a panic, and a
//! path that is accepted can only name something inside the folder, by
//! names that are no dotfile, separator, drive, stream or escape.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(path) = std::str::from_utf8(data) else {
        return;
    };
    let _ = hywarp_links::is_app_path(path);
    let Some((segments, folder)) = hywarp_links::public_path(path) else {
        return;
    };
    assert!(path.len() <= hywarp_links::PUBLIC_PATH_MAX);
    assert!(!segments.is_empty() && segments.len() <= hywarp_links::PUBLIC_DEPTH_MAX);
    for name in &segments {
        assert!(hywarp_links::is_public_name(name), "{name:?}");
        assert!(!name.is_empty() && !name.starts_with('.') && !name.ends_with('.'));
        assert!(
            name.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')),
            "{name:?}"
        );
        // Each name stays one component of a path, on every system.
        let mut parts = std::path::Path::new(name).components();
        assert!(matches!(
            parts.next(),
            Some(std::path::Component::Normal(_))
        ));
        assert!(parts.next().is_none(), "{name:?}");
    }
    // The segments are the path, nothing dropped or added.
    let rebuilt = format!("/{}{}", segments.join("/"), if folder { "/" } else { "" });
    assert_eq!(rebuilt, path);
});
