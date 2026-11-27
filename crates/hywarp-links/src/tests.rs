// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[test]
fn slugs() {
    assert_eq!(check_slug(" Launch-2026_a ").unwrap(), "Launch-2026_a");
    assert_eq!(check_slug(&"a".repeat(SLUG_MAX)).unwrap().len(), SLUG_MAX);
    for bad in [
        "",
        "  ",
        "a b",
        "a/b",
        "a.b",
        "ünï",
        "a?b",
        &"a".repeat(SLUG_MAX + 1),
    ] {
        let err = check_slug(bad).unwrap_err();
        assert!(err.starts_with("must be 1 to 64"), "{bad}: {err}");
    }
    for reserved in ["api", "Dashboard", "SIGN-IN", "404"] {
        assert_eq!(
            check_slug(reserved).unwrap_err(),
            "is reserved, choose another"
        );
    }
    assert!(is_reserved("Healthz"));
    assert!(!is_reserved("healthy"));
}

/// Every top-level route of the frontend is reserved, so no slug hides a
/// page.
#[test]
fn the_frontend_routes_are_reserved() {
    let routes = concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/src/routes");
    let mut names = Vec::new();
    for entry in std::fs::read_dir(routes).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if name.starts_with("__") || name == "index.tsx" {
            continue;
        }
        if name.starts_with('(') || name.starts_with('_') {
            // Groups and layouts add no path segment: their children do.
            for child in std::fs::read_dir(entry.path()).unwrap() {
                let child = child.unwrap().file_name().into_string().unwrap();
                if child != "route.tsx" {
                    names.push(child.trim_end_matches(".tsx").to_string());
                }
            }
        } else {
            names.push(name.trim_end_matches(".tsx").to_string());
        }
    }
    assert!(names.contains(&"dashboard".to_string()), "{names:?}");
    for name in names {
        assert!(is_reserved(&name), "{name} is a page but not reserved");
    }
}

#[test]
fn organization_slugs() {
    assert_eq!(check_organization_slug(" Acme-2 ").unwrap(), "acme-2");
    assert_eq!(check_organization_slug("abc").unwrap(), "abc");
    let longest = "a".repeat(ORGANIZATION_SLUG_MAX);
    assert_eq!(check_organization_slug(&longest).unwrap(), longest);
    for bad in [
        "",
        "ab",
        "-abc",
        "abc-",
        "a_bc",
        "a bc",
        "ünïcode",
        &"a".repeat(ORGANIZATION_SLUG_MAX + 1),
    ] {
        let err = check_organization_slug(bad).unwrap_err();
        assert!(err.starts_with("must be 3 to 40"), "{bad}: {err}");
    }
    assert_eq!(
        check_organization_slug("Admin").unwrap_err(),
        "is reserved, choose another"
    );
}

#[test]
fn organization_slugs_from_names() {
    assert_eq!(organization_slug_from("  Acme, Inc. "), "acme-inc");
    assert_eq!(organization_slug_from("a  b--c"), "a-b-c");
    assert_eq!(organization_slug_from("Ünïcode Co"), "n-code-co");
    assert_eq!(organization_slug_from("!!!"), "");
    // Cut to the longest slug, without a dash left at the end.
    let name = format!("{} b", "a".repeat(ORGANIZATION_SLUG_MAX - 1));
    assert_eq!(
        organization_slug_from(&name),
        "a".repeat(ORGANIZATION_SLUG_MAX - 1)
    );
    let long = "x".repeat(ORGANIZATION_SLUG_MAX + 5);
    assert_eq!(organization_slug_from(&long).len(), ORGANIZATION_SLUG_MAX);
}

#[test]
fn generated_slugs() {
    let slug = generate_slug(&[0, 1, 31, 32, 255, 100, 7]);
    assert_eq!(slug, "23z2z69");
    assert_eq!(slug.len(), GENERATED_LEN);
    assert!(check_slug(&slug).is_ok());
    // Every byte maps to an allowed character.
    for byte in 0..=255u8 {
        let slug = generate_slug(&[byte; GENERATED_LEN]);
        assert!(
            slug.chars().all(|c| ALPHABET.contains(&(c as u8))),
            "{byte}"
        );
    }
    assert_eq!(ALPHABET.len(), 32);
}

#[test]
fn targets() {
    let own = "hywarp.example";
    let ok = |url: &str| check_target(url, own).unwrap();
    assert_eq!(ok(" https://example.com "), "https://example.com");
    assert_eq!(
        ok("HTTP://Example.com:8080/a/b?c=d#e"),
        "http://Example.com:8080/a/b?c=d#e"
    );
    assert_eq!(
        ok("https://[2001:db8::1]:443/x"),
        "https://[2001:db8::1]:443/x"
    );
    assert_eq!(
        ok("https://e.com/bücher?q=é#ß"),
        "https://e.com/b%C3%BCcher?q=%C3%A9#%C3%9F"
    );
    assert_eq!(
        ok("https://xn--bcher-kva.example/"),
        "https://xn--bcher-kva.example/"
    );
    assert_eq!(ok("https://example.com?q=1"), "https://example.com?q=1");
    assert_eq!(
        ok(&format!("https://e.com/{}", "a".repeat(TARGET_MAX - 14))).len(),
        TARGET_MAX
    );

    let err = |url: &str| check_target(url, own).unwrap_err();
    assert_eq!(
        err(&format!("https://e.com/{}", "a".repeat(TARGET_MAX))),
        "must be at most 2048 characters"
    );
    // Counted once encoded.
    assert_eq!(
        err(&format!("https://e.com/{}", "é".repeat(TARGET_MAX / 6 + 1))),
        "must be at most 2048 characters"
    );
    for spaced in ["https://e.com/a b", "https://e.com/\u{7}"] {
        assert_eq!(err(spaced), "must not contain spaces");
    }
    for scheme in [
        "ftp://e.com",
        "javascript:alert(1)",
        "e.com",
        "//e.com",
        "data://x",
    ] {
        assert_eq!(
            err(scheme),
            "must start with http:// or https://",
            "{scheme}"
        );
    }
    for creds in [
        "https://bank.example@evil.example",
        "https://u:p@e.com/",
        "https://@e.com",
    ] {
        assert_eq!(err(creds), "must not contain a user name or password");
    }
    for host in [
        "https://",
        "https:///path",
        "https://:443",
        "https://[]",
        "https://e%2ecom",
        "https://e.com\\x",
        "https://bücher.example/",
    ] {
        assert_eq!(
            err(host),
            "must have a valid host (an international name in its xn-- form)",
            "{host}"
        );
    }
    for loop_back in [
        "https://hywarp.example/abc",
        "http://HYWARP.example:8080/x",
        "https://hywarp.example./x",
    ] {
        assert_eq!(
            err(loop_back),
            "must not point at this service",
            "{loop_back}"
        );
    }
    // An address on IPv6, as this service's own host.
    assert_eq!(
        check_target("http://[::1]:8080/a", "[::1]:8080").unwrap_err(),
        "must not point at this service"
    );
}

#[test]
fn public_hosts() {
    assert_eq!(public_host("https://hywarp.example"), "hywarp.example");
    assert_eq!(public_host("http://127.0.0.1:8080"), "127.0.0.1");
    assert_eq!(public_host("http://[::1]:8080"), "::1");
    assert_eq!(public_host("https://hywarp.example/"), "hywarp.example");
    assert_eq!(public_host("hywarp.example"), "hywarp.example");
}
