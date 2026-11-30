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
fn a_code_for_an_html_page_is_the_svg_element_alone() {
    let document = svg("https://hy.example/abc").unwrap();
    let element = inline("https://hy.example/abc").unwrap();
    assert!(element.starts_with("<svg "), "{element}");
    assert!(element.ends_with("</svg>"), "{element}");
    assert_eq!(
        format!("<?xml version=\"1.0\" standalone=\"yes\"?>{element}"),
        document
    );
    assert!(inline(&"a".repeat(4000)).is_err());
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
