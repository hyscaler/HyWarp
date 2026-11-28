// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[test]
fn a_short_url_becomes_an_svg_document() {
    let svg = svg("https://hy.example/abc").unwrap();
    assert!(svg.starts_with("<?xml"), "{svg}");
    assert!(svg.contains("<svg"), "{svg}");
    assert!(svg.contains("viewBox="), "{svg}");
    assert!(!svg.contains("<script"), "{svg}");
}

#[test]
fn text_too_long_for_a_code_has_none() {
    assert!(svg(&"a".repeat(4000)).is_err());
}

#[test]
fn the_answer_of_text_too_long_is_an_error() {
    assert!(response(&"a".repeat(4000)).is_err());
    assert!(response("https://hy.example/abc").is_ok());
}
