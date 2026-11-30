// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn png() -> Vec<u8> {
    let mut bytes = PNG.to_vec();
    bytes.extend_from_slice(b"\0\0\0\rIHDR\0\0\0\x01");
    bytes
}

fn webp(codec: &[u8]) -> Vec<u8> {
    let mut bytes = b"RIFF\x24\0\0\0WEBP".to_vec();
    bytes.extend_from_slice(codec);
    bytes
}

#[test]
fn formats_are_told_from_the_bytes() {
    assert_eq!(logo_type(&png()), Some(LogoType::Png));
    assert_eq!(
        logo_type(b"\xff\xd8\xff\xe0\0\x10JFIF"),
        Some(LogoType::Jpeg)
    );
    assert_eq!(logo_type(b"\xff\xd8\xff"), Some(LogoType::Jpeg));
    for codec in [b"VP8 ", b"VP8L", b"VP8X"] {
        assert_eq!(logo_type(&webp(codec)), Some(LogoType::Webp));
    }
}

#[test]
fn everything_else_is_refused() {
    let refused: [&[u8]; 12] = [
        b"",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
        b"<?xml version=\"1.0\"?><svg></svg>",
        b"<!doctype html><script>alert(1)</script>",
        b"GIF89a",
        b"\xff\xd8",
        // A PNG signature with nothing, or something else, after it.
        PNG,
        b"\x89PNG\r\n\x1a\n\0\0\0\rIDAT",
        // RIFF holding something else, or WebP of an unknown kind.
        b"RIFF\x24\0\0\0WAVEfmt ",
        b"RIFF\x24\0\0\0WEBPXYZ ",
        b"RIFF\x24\0\0\0WEBP",
        b"XIFF\x24\0\0\0WEBPVP8 ",
    ];
    for bytes in refused {
        assert_eq!(logo_type(bytes), None, "{bytes:?}");
    }
    // A signature that starts one byte late is not one.
    let mut shifted = vec![0];
    shifted.extend_from_slice(&png());
    assert_eq!(logo_type(&shifted), None);
}

#[test]
fn the_size_is_capped() {
    let mut bytes = png();
    bytes.resize(LOGO_MAX, 0);
    assert_eq!(logo_type(&bytes), Some(LogoType::Png));
    bytes.push(0);
    assert_eq!(logo_type(&bytes), None);
    assert_eq!(LOGO_MAX, 262_144);
}

#[test]
fn content_types_round_trip() {
    assert_eq!(LogoType::Png.content_type(), "image/png");
    assert_eq!(LogoType::Jpeg.content_type(), "image/jpeg");
    assert_eq!(LogoType::Webp.content_type(), "image/webp");
    for kind in LogoType::ALL {
        assert_eq!(LogoType::from_content_type(kind.content_type()), Some(kind));
    }
    assert_eq!(LogoType::from_content_type("image/svg+xml"), None);
    assert_eq!(LogoType::from_content_type(""), None);
}
