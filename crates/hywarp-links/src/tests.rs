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
        assert!(err.starts_with("Use 1 to 64"), "{bad}: {err}");
    }
    for reserved in ["api", "Dashboard", "SIGN-IN", "404"] {
        assert_eq!(
            check_slug(reserved).unwrap_err(),
            "This slug is reserved. Choose another."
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
        assert!(err.starts_with("Use 3 to 40"), "{bad}: {err}");
    }
    assert_eq!(
        check_organization_slug("Admin").unwrap_err(),
        "This slug is reserved. Choose another."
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
    let ok = |url: &str| check_target(url, &[own]).unwrap();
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

    let err = |url: &str| check_target(url, &[own]).unwrap_err();
    assert_eq!(
        err(&format!("https://e.com/{}", "a".repeat(TARGET_MAX))),
        "Use at most 2048 characters."
    );
    // Counted once encoded.
    assert_eq!(
        err(&format!("https://e.com/{}", "é".repeat(TARGET_MAX / 6 + 1))),
        "Use at most 2048 characters."
    );
    for spaced in ["https://e.com/a b", "https://e.com/\u{7}"] {
        assert_eq!(err(spaced), "The destination cannot contain spaces.");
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
            "The destination must start with http:// or https://.",
            "{scheme}"
        );
    }
    for creds in [
        "https://bank.example@evil.example",
        "https://u:p@e.com/",
        "https://@e.com",
    ] {
        assert_eq!(
            err(creds),
            "Remove the user name and password from the destination."
        );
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
            "The destination needs a valid host. Write an international name in its xn-- form.",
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
            "The destination cannot point at this service. Use the address it leads to.",
            "{loop_back}"
        );
    }
    // An address on IPv6, as this service's own host.
    assert_eq!(
        check_target("http://[::1]:8080/a", &["[::1]:8080"]).unwrap_err(),
        "The destination cannot point at this service. Use the address it leads to."
    );
}

#[test]
fn targets_may_not_point_at_any_own_host() {
    let own = ["hywarp.example", "s.example:8443"];
    for url in [
        "https://hywarp.example/a",
        "https://S.Example/a",
        "http://s.example.:80/a",
    ] {
        assert_eq!(
            check_target(url, &own).unwrap_err(),
            "The destination cannot point at this service. Use the address it leads to.",
            "{url}"
        );
    }
    assert!(check_target("https://other.example/a", &own).is_ok());
    assert!(check_target("https://s.example/a", &[]).is_ok());
}

#[test]
fn public_hosts() {
    assert_eq!(public_host("https://hywarp.example"), "hywarp.example");
    assert_eq!(public_host("http://127.0.0.1:8080"), "127.0.0.1");
    assert_eq!(public_host("http://[::1]:8080"), "::1");
    assert_eq!(public_host("https://hywarp.example/"), "hywarp.example");
    assert_eq!(public_host("hywarp.example"), "hywarp.example");
}

#[test]
fn referrer_hosts() {
    let long_label = format!("{}.com", "a".repeat(63));
    for (referrer, host) in [
        ("https://News.Example.com/a/b?c=d#e", "news.example.com"),
        (" HTTP://example.org:8080/x ", "example.org"),
        ("https://sub.example.co.uk./", "sub.example.co.uk"),
        ("https://localhost/", "localhost"),
        ("https://xn--bcher-kva.example/", "xn--bcher-kva.example"),
        (&format!("https://{long_label}"), &long_label),
    ] {
        assert_eq!(
            referrer_host(referrer, "hyw.example").as_deref(),
            Some(host)
        );
    }
    let long = format!(
        "{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(61)
    );
    assert_eq!(long.len(), HOST_MAX);
    assert_eq!(
        referrer_host(&format!("https://{long}"), "hyw.example"),
        Some(long.clone())
    );
    for bad in [
        "",
        "example.com",
        "ftp://example.com/",
        "android-app://com.example",
        "https://",
        "https://user:pw@example.com/",
        "https://127.0.0.1/",
        "https://[::1]/",
        "https://10.0.0.1:80/",
        "https://example.123/",
        "https://exa mple.com/",
        "https://ex\u{e4}mple.com/",
        "https://-a.com/",
        "https://a-.com/",
        "https://a..com/",
        "https://.com/",
        "https://a_b.com/",
        &format!("https://{}.com", "a".repeat(64)),
        &format!("https://{long}x"),
        "https://HYW.example/dashboard",
        "https://hyw.example:8443/dashboard",
        "https://hyw.example./",
    ] {
        assert_eq!(referrer_host(bad, "hyw.example"), None, "{bad}");
    }
}

#[test]
fn bots() {
    for bot in [
        "",
        "   ",
        "Googlebot/2.1 (+http://www.google.com/bot.html)",
        "curl/8.5.0",
        "Wget/1.21",
        "python-requests/2.31",
        "Go-http-client/1.1",
        "Slackbot-LinkExpanding 1.0",
        "facebookexternalhit/1.1",
        "Mozilla/5.0 (compatible; bingbot/2.0)",
        "Mozilla/5.0 HeadlessChrome/120",
        "Java/17.0.2",
        "Pingdom monitor",
        "WebSpider",
        "Yahoo! Slurp",
        "Mozilla/5.0 WebCrawler",
        "LinkPreviewFetcher",
    ] {
        assert!(is_bot(bot), "{bot}");
    }
    for human in [
        "Mozilla/5.0 (X11; Linux x86_64; rv:120.0) Gecko/20100101 Firefox/120.0",
        "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 Safari/604.1",
    ] {
        assert!(!is_bot(human), "{human}");
    }
    // Only the start of a long agent is read.
    assert!(!is_bot(&format!("{}bot", "a".repeat(512))));
    assert!(is_bot(&format!("{}bot", "a".repeat(509))));
}

const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
const DESKTOP_CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[test]
fn phones_and_tablets_by_user_agent() {
    for mobile in [
        IPHONE,
        "Mozilla/5.0 (iPad; CPU OS 16_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/16.6 Safari/604.1",
        "Mozilla/5.0 (iPod; U; CPU like Mac OS X; en) AppleWebKit/420.1",
        // An Android phone, and a tablet, which leaves out "Mobile".
        "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
        "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        "Mozilla/5.0 (Tablet; rv:133.0) Gecko/133.0 Firefox/133.0",
        "Mozilla/5.0 (Mobile; rv:48.0) Gecko/48.0 Firefox/48.0 KAIOS/2.5",
        "Opera/9.80 (J2ME/MIDP; Opera Mini/7.1.32052/29.3709; U; en) Presto/2.8.119 Version/11.10",
        "Mozilla/5.0 (BlackBerry; U; BlackBerry 9900; en) AppleWebKit/534.11+",
        "Mozilla/5.0 (X11; U; Linux armv7l; en-us) AppleWebKit/531.2+ (KHTML, like Gecko) Version/5.0 Safari/533.2+ Kindle/3.0+",
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Silk/108.4.1 like Chrome/108.0.5359.220 Safari/537.36",
        "MOZILLA/5.0 (IPHONE; CPU IPHONE OS 17_5 LIKE MAC OS X)",
    ] {
        assert!(is_mobile(None, Some(mobile)), "{mobile}");
        // A hint of "not mobile" settles nothing: Android tablets send it.
        assert!(is_mobile(Some("?0"), Some(mobile)), "{mobile}");
    }
    for other in [
        DESKTOP_CHROME,
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Safari/605.1.15",
        "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0",
        "WhatsApp/2.23.20.0 A",
        "okhttp/4.12.0",
    ] {
        assert!(!is_mobile(None, Some(other)), "{other}");
        assert!(!is_mobile(Some("?0"), Some(other)), "{other}");
        assert!(!is_mobile(Some("yes"), Some(other)), "{other}");
    }
    // Only the start of a long agent is read.
    assert!(!is_mobile(
        None,
        Some(&format!("{}android", "a".repeat(512)))
    ));
    assert!(is_mobile(
        None,
        Some(&format!("{}android", "a".repeat(505)))
    ));
}

#[test]
fn the_mobile_hint_settles_it_for_a_browser() {
    assert!(is_mobile(Some("?1"), Some(DESKTOP_CHROME)));
    assert!(is_mobile(Some(" ?1 "), Some(DESKTOP_CHROME)));
    assert!(!is_mobile(Some("?0"), Some(DESKTOP_CHROME)));
    assert!(!is_mobile(Some("1"), Some(DESKTOP_CHROME)));
    assert!(!is_mobile(Some(""), Some(DESKTOP_CHROME)));
}

#[test]
fn programs_are_never_mobile() {
    // No agent, an empty one, and crawlers that copy a phone's agent.
    let googlebot = "Mozilla/5.0 (Linux; Android 6.0.1; Nexus 5X Build/MMB29P) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)";
    for hint in [None, Some("?1"), Some("?0")] {
        assert!(!is_mobile(hint, None));
        assert!(!is_mobile(hint, Some("")));
        assert!(!is_mobile(hint, Some(googlebot)));
        assert!(!is_mobile(hint, Some("curl/8.5.0")));
        assert!(!is_mobile(
            hint,
            Some("facebookexternalhit/1.1 (iPhone; Mobile)")
        ));
    }
}

#[test]
fn days() {
    for (day, label) in [
        (0, "1970-01-01"),
        (59, "1970-03-01"),
        (19_675, "2023-11-14"),
        (11_016, "2000-02-29"),
        (-1, "1969-12-31"),
        (-719_468, "0000-03-01"),
        (2_932_896, "9999-12-31"),
    ] {
        assert_eq!(day_label(day), label);
    }
    assert_eq!(day_of(1_700_000_000), 19_675);
    assert_eq!(day_of(86_399), 0);
    assert_eq!(day_of(86_400), 1);
    assert_eq!(day_of(-1), -1);
    // Never a panic at the extremes.
    let _ = day_label(i64::MAX);
    let _ = day_label(i64::MIN);
}

#[test]
fn host_patterns() {
    let long = format!(
        "{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(61)
    );
    for (pattern, normal) in [
        (" Example.COM ", "example.com"),
        ("evil.example.", "evil.example"),
        ("zip", "zip"),
        ("xn--bcher-kva.example", "xn--bcher-kva.example"),
        ("a-1.b2", "a-1.b2"),
        (&long, &long),
    ] {
        assert_eq!(check_host_pattern(pattern).as_deref(), Ok(normal));
    }
    for bad in [
        "",
        " ",
        ".",
        "example..com",
        ".example.com",
        "-a.com",
        "a-.com",
        "a_b.com",
        "*.example.com",
        "ex\u{e4}mple.com",
        "example.com/path",
        "example.com:80",
        "https://example.com",
        "user@example.com",
        "10.0.0.1",
        "example.123",
        "[::1]",
        &format!("{}.com", "a".repeat(64)),
        &format!("{long}x"),
    ] {
        let err = check_host_pattern(bad).unwrap_err();
        assert!(err.starts_with("Enter a host name"), "{bad}: {err}");
    }
}

#[test]
fn target_hosts() {
    for (target, host) in [
        ("https://Evil.Example/a?b#c", "evil.example"),
        ("http://evil.example:8080", "evil.example"),
        ("https://evil.example./x", "evil.example"),
        ("https://user@evil.example/x", "evil.example"),
        ("https://[::1]:80/", "::1"),
        ("evil.example/x", "evil.example"),
        ("https://", ""),
    ] {
        assert_eq!(target_host(target), host, "{target}");
    }
}

#[test]
fn blocklists() {
    let list = Blocklist::new(["Evil.example", "bad.co.uk.", "not a host", "zip"]);
    assert_eq!(list, Blocklist::new(["zip", "bad.co.uk", "evil.example"]));
    for blocked in [
        "evil.example",
        "EVIL.example.",
        "a.evil.example",
        "a.b.c.evil.example",
        "bad.co.uk",
        "x.bad.co.uk",
        "files.zip",
        "zip",
    ] {
        assert!(list.blocks_host(blocked), "{blocked}");
    }
    for free in [
        "",
        "example",
        "notevil.example",
        "evil.example.org",
        "co.uk",
        "uk",
        "zipped",
        "evil-example",
        "not a host",
    ] {
        assert!(!list.blocks_host(free), "{free}");
    }
    assert!(list.blocks("https://A.Evil.Example:8443/path?q#f"));
    assert!(list.blocks("http://user@evil.example/"));
    assert!(!list.blocks("https://example.com/evil.example"));
    assert!(!list.blocks("https://example.com/?u=https://evil.example"));
    assert!(!Blocklist::default().blocks("https://evil.example"));
}

#[test]
fn statuses() {
    let now = 1_700_000_000;
    // Expired at the second it names, not before.
    for (expires_at, disabled_at, status) in [
        (None, None, LinkStatus::Active),
        (Some(now + 1), None, LinkStatus::Active),
        (Some(now), None, LinkStatus::Expired),
        (Some(now - 1), None, LinkStatus::Expired),
        (None, Some(now - 5), LinkStatus::Disabled),
        (Some(now + 1), Some(now - 5), LinkStatus::Disabled),
        (Some(now - 1), Some(now - 5), LinkStatus::Disabled),
    ] {
        assert_eq!(
            link_status(None, false, expires_at, disabled_at, now),
            status
        );
        // A block wins over disabled and expired, a takedown over
        // everything.
        assert_eq!(
            link_status(None, true, expires_at, disabled_at, now),
            LinkStatus::Blocked
        );
        for blocked in [false, true] {
            assert_eq!(
                link_status(Some(now - 9), blocked, expires_at, disabled_at, now),
                LinkStatus::TakenDown
            );
        }
    }
    for (status, name) in [
        (LinkStatus::Active, "active"),
        (LinkStatus::Expired, "expired"),
        (LinkStatus::Disabled, "disabled"),
        (LinkStatus::TakenDown, "taken_down"),
        (LinkStatus::Blocked, "blocked"),
    ] {
        assert_eq!(status.as_str(), name);
    }
}

#[test]
fn utc_labels() {
    for (unix, label) in [
        (0, "1970-01-01T00:00:00Z"),
        (59, "1970-01-01T00:00:59Z"),
        (3_599, "1970-01-01T00:59:59Z"),
        (86_399, "1970-01-01T23:59:59Z"),
        (1_700_000_000, "2023-11-14T22:13:20Z"),
        (951_782_400, "2000-02-29T00:00:00Z"),
        (-1, "1969-12-31T23:59:59Z"),
    ] {
        assert_eq!(utc_label(unix), label);
    }
    let _ = utc_label(i64::MAX);
    let _ = utc_label(i64::MIN);
}

#[test]
fn utc_times_are_read() {
    for (text, unix) in [
        ("1970-01-01", 0),
        ("1970-01-01T00:00:00Z", 0),
        ("2023-11-14T22:13:20Z", 1_700_000_000),
        (" 2023-11-14t22:13:20z ", 1_700_000_000),
        ("2023-11-14 22:13:20", 1_700_000_000),
        ("2023-11-14T22:13:20+00:00", 1_700_000_000),
        ("2023-11-14T22:13", 1_699_999_980),
        ("2023-11-14T22:13Z", 1_699_999_980),
        ("2023-11-14Z", 1_699_920_000),
        ("2000-02-29T00:00:00Z", 951_782_400),
        ("2024-02-29", 1_709_164_800),
        ("2023-04-30", 1_682_812_800),
        ("2023-12-31T23:59:59Z", 1_704_067_199),
        ("9999-12-31T23:59:59Z", 253_402_300_799),
    ] {
        assert_eq!(parse_utc(text), Some(unix), "{text}");
    }
    for bad in [
        "",
        "2023",
        "2023-11",
        "2023-11-14-01",
        "23-11-14",
        "2023-1-14",
        "2023-11-4",
        "+023-11-14",
        "2023-11-14T",
        "2023-11-14T22",
        "2023-11-14T2:13",
        "2023-11-14T22:3",
        "2023-11-14T22:13:2",
        "2023-11-14T22:13:20:00",
        "2023-11-14T22:13:20+01:00",
        "2023-11-14T22:13:20.5Z",
        "1969-12-31T23:59:59Z",
        "2023-00-10",
        "2023-13-10",
        "2023-11-00",
        "2023-11-31",
        "2023-02-29",
        "2100-02-29",
        "2023-01-32",
        "2023-11-14T24:00",
        "2023-11-14T23:60",
        "2023-11-14T23:59:60",
        "２０２３-11-14",
    ] {
        assert_eq!(parse_utc(bad), None, "{bad}");
    }
    // Days over a whole 400 year cycle read back as they were written.
    for day in (0..146_097).step_by(13) {
        let unix = day * 86_400 + 45_296;
        assert_eq!(parse_utc(&utc_label(unix)), Some(unix), "{day}");
    }
    // The last day of every month is a date, and the day after it is not.
    for year in [1970, 1999, 2000, 2023, 2024, 2100, 2400] {
        for month in 1..=12 {
            let last = month_days(year, month);
            let date = format!("{year:04}-{month:02}-{last:02}");
            let unix = parse_utc(&date).unwrap();
            assert_eq!(day_label(day_of(unix)), date);
            let after = format!("{year:04}-{month:02}-{:02}", last + 1);
            assert_eq!(parse_utc(&after), None, "{after}");
        }
    }
}

#[test]
fn tag_names() {
    assert_eq!(check_tag("  Promo 2026 ").unwrap(), "Promo 2026");
    assert_eq!(check_tag("ünï ☃").unwrap(), "ünï ☃");
    assert_eq!(
        check_tag(&"é".repeat(TAG_MAX)).unwrap().chars().count(),
        TAG_MAX
    );
    for bad in [
        "",
        "   ",
        "a\nb",
        "a\u{7}",
        "a\tb",
        &"a".repeat(TAG_MAX + 1),
    ] {
        let err = check_tag(bad).unwrap_err();
        assert!(err.starts_with("Use 1 to 32"), "{bad:?}: {err}");
    }
    assert_eq!(tag_key("ProMo"), "promo");
}

#[test]
fn descriptions() {
    assert_eq!(check_description("").unwrap(), "");
    assert_eq!(check_description("   ").unwrap(), "");
    assert_eq!(
        check_description("  Rockets, anvils & more ☃ ").unwrap(),
        "Rockets, anvils & more ☃"
    );
    assert_eq!(
        check_description(&"é".repeat(DESCRIPTION_MAX))
            .unwrap()
            .chars()
            .count(),
        DESCRIPTION_MAX
    );
    // Spaces around it do not count towards the length.
    assert!(check_description(&format!(" {} ", "a".repeat(DESCRIPTION_MAX))).is_ok());
    for bad in ["a\nb", "a\u{7}", "a\tb", &"a".repeat(DESCRIPTION_MAX + 1)] {
        let err = check_description(bad).unwrap_err();
        assert_eq!(err, "Use at most 280 characters on one line.", "{bad:?}");
    }
}

#[test]
fn tag_sets() {
    let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(check_tags(&[]).unwrap(), Vec::<String>::new());
    assert_eq!(
        check_tags(&names(&[" Promo", "news", "PROMO", "News"])).unwrap(),
        names(&["Promo", "news"])
    );
    let ten: Vec<String> = (0..TAGS_PER_LINK_MAX).map(|n| format!("t{n}")).collect();
    assert_eq!(check_tags(&ten).unwrap().len(), TAGS_PER_LINK_MAX);
    let mut eleven = ten.clone();
    eleven.push("more".into());
    assert_eq!(
        check_tags(&eleven).unwrap_err(),
        "A link has at most 10 tags."
    );
    // Repeats do not count twice.
    eleven.push("T0".into());
    assert!(check_tags(&eleven).is_err());
    assert!(check_tags(&names(&["ok", ""])).is_err());
}

/// The page names are reserved, so no slug takes them, and the
/// application answers every other reserved name itself.
#[test]
fn page_names_are_reserved_and_left_to_pages() {
    for page in PAGE_NAMES {
        assert!(is_reserved(page), "{page}");
        assert!(!is_app_path(page), "{page}");
        assert!(!is_app_path(&page.to_ascii_uppercase()), "{page}");
    }
    for app in ["dashboard", "API", "sign-in", "assets", "healthz", "404"] {
        assert!(is_app_path(app), "{app}");
    }
    // A name that is not reserved is no path of the application's.
    assert!(!is_app_path("contact"));
}

#[test]
fn public_names() {
    for good in [
        "privacy",
        "index.html",
        "logo.PNG",
        "a",
        "site-v2_final.min.css",
        "a.b.c",
        "com10",
        "console.log",
        "lpt",
        "nullable",
        &"a".repeat(PUBLIC_NAME_MAX),
    ] {
        assert!(is_public_name(good), "{good}");
    }
    for bad in [
        "",
        ".",
        "..",
        "...",
        ".env",
        ".git",
        ".well-known",
        "index.html.",
        "a b",
        "a/b",
        "a\\b",
        "c:",
        "C:a",
        "file.txt::$DATA",
        "PROGRA~1",
        "a%2e",
        "a\0b",
        "é",
        "a*",
        "a?",
        "con",
        "CON",
        "Nul.txt",
        "aux.html",
        "prn",
        "com1",
        "COM9.log",
        "lpt0",
        "conin$",
        &"a".repeat(PUBLIC_NAME_MAX + 1),
    ] {
        assert!(!is_public_name(bad), "{bad:?}");
    }
}

#[test]
fn public_paths() {
    assert_eq!(public_path("/privacy"), Some((vec!["privacy"], false)));
    assert_eq!(public_path("/privacy/"), Some((vec!["privacy"], true)));
    assert_eq!(
        public_path("/assets/img/logo.png"),
        Some((vec!["assets", "img", "logo.png"], false))
    );
    let deepest = "/a".repeat(PUBLIC_DEPTH_MAX);
    assert_eq!(public_path(&deepest).unwrap().0.len(), PUBLIC_DEPTH_MAX);
    let longest = ["a", "b", "c", "d"]
        .map(|c| format!("/{}", c.repeat(PUBLIC_NAME_MAX)))
        .concat();
    assert_eq!(longest.len(), PUBLIC_PATH_MAX);
    assert!(public_path(&longest).is_some());
    for bad in [
        "",
        "/",
        "//",
        "privacy",
        "/privacy//",
        "//privacy",
        "/privacy//index.html",
        "/../etc/passwd",
        "/privacy/../../.env",
        "/privacy/./index.html",
        "/privacy/%2e%2e/%2e%2e/.env",
        "/%2e%2e%2f.env",
        "/privacy%2F..%2F..%2F.env",
        "/..%5c..%5c.env",
        "/privacy\\..\\..\\.env",
        "/C:/Windows/win.ini",
        "/c:",
        "/\\\\server\\share",
        "/privacy/index.html%00.png",
        "/privacy/index.html\0.png",
        "/.env",
        "/privacy/.git/config",
        "/privacy/.htaccess",
        "/privacy/index.html::$DATA",
        "/PRIVAC~1/index.html",
        "/con/index.html",
        "/privacy/aux.html",
        "/%c0%ae%c0%ae/.env",
        "/privacy/\u{2215}etc",
        &format!("{deepest}/a"),
        // One byte too long, though every name is good.
        &format!("{longest}/"),
    ] {
        assert_eq!(public_path(bad), None, "{bad:?}");
    }
}
