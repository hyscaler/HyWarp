// SPDX-License-Identifier: AGPL-3.0-or-later
//! Uploaded logos and organization descriptions: never a panic; bytes are
//! taken for an image only when they start as a PNG, JPEG or WebP file and
//! fit the cap, so nothing that starts as markup, an SVG included, ever
//! passes; the type served is one of the three; an accepted description is
//! accepted again unchanged.
#![no_main]

use hywarp_links::logo::{LOGO_MAX, LogoType, logo_type};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some(kind) = logo_type(data) {
        assert!(data.len() <= LOGO_MAX);
        let starts: &[u8] = match kind {
            LogoType::Png => b"\x89PNG\r\n\x1a\n",
            LogoType::Jpeg => b"\xff\xd8\xff",
            LogoType::Webp => b"RIFF",
        };
        assert!(data.starts_with(starts));
        assert!(!data.starts_with(b"<"));
        assert!(matches!(
            kind.content_type(),
            "image/png" | "image/jpeg" | "image/webp"
        ));
        assert_eq!(LogoType::from_content_type(kind.content_type()), Some(kind));
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    assert_eq!(
        LogoType::from_content_type(text).map(LogoType::content_type),
        LogoType::from_content_type(text).map(|_| text)
    );
    if let Ok(description) = hywarp_links::check_description(text) {
        assert!(description.chars().count() <= hywarp_links::DESCRIPTION_MAX);
        assert_eq!(
            hywarp_links::check_description(&description).as_deref(),
            Ok(description.as_str())
        );
    }
});
