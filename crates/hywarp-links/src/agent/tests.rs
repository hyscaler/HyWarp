// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const FIREFOX_LINUX: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:120.0) Gecko/20100101 Firefox/120.0";
const CHROME_WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
const SAFARI_IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) \
     AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1";

fn agent(device: Device, system: &'static str, browser: &'static str) -> Agent {
    Agent {
        device,
        system,
        browser,
    }
}

#[test]
fn agents_are_classified() {
    use Device::{Desktop, Other, Phone, Tablet};
    for (header, expected) in [
        (FIREFOX_LINUX, agent(Desktop, "Linux", "Firefox")),
        (CHROME_WINDOWS, agent(Desktop, "Windows", "Chrome")),
        (SAFARI_IPHONE, agent(Phone, "iOS", "Safari")),
        (
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 \
             (KHTML, like Gecko) Version/17.0 Safari/605.1.15",
            agent(Desktop, "macOS", "Safari"),
        ),
        (
            "Mozilla/5.0 (Macintosh; PPC) Safari/85",
            agent(Desktop, "macOS", "Safari"),
        ),
        (
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/120.0.0.0 Safari/537.36 Edg/120.0.0.0",
            agent(Desktop, "Windows", "Edge"),
        ),
        (
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/120.0.0.0 Safari/537.36 OPR/106.0.0.0",
            agent(Desktop, "Windows", "Opera"),
        ),
        (
            "Mozilla/5.0 (iPad; CPU OS 17_0 like Mac OS X) AppleWebKit/605.1.15 \
             (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1",
            agent(Tablet, "iOS", "Safari"),
        ),
        (
            "Mozilla/5.0 (iPod touch; CPU OS 15_0 like Mac OS X) AppleWebKit/605.1.15 \
             (KHTML, like Gecko) CriOS/120.0 Safari/604.1",
            agent(Phone, "iOS", "Chrome"),
        ),
        (
            "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/120.0.0.0 Mobile Safari/537.36",
            agent(Phone, "Android", "Chrome"),
        ),
        (
            "Mozilla/5.0 (Linux; Android 13; SM-X700) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/120.0.0.0 Safari/537.36",
            agent(Tablet, "Android", "Chrome"),
        ),
        (
            "Mozilla/5.0 (Linux; Android 13; SM-S911B) AppleWebKit/537.36 (KHTML, like Gecko) \
             SamsungBrowser/23.0 Chrome/115.0.0.0 Mobile Safari/537.36",
            agent(Phone, "Android", "Samsung Internet"),
        ),
        (
            "Mozilla/5.0 (Android 14; Mobile; rv:120.0) Gecko/120.0 Firefox/120.0",
            agent(Phone, "Android", "Firefox"),
        ),
        (
            "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 \
             (KHTML, like Gecko) FxiOS/120.0 Mobile/15E148 Safari/605.1.15",
            agent(Phone, "iOS", "Firefox"),
        ),
        (
            "Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) \
             Chrome/120.0.0.0 Safari/537.36",
            agent(Desktop, "ChromeOS", "Chrome"),
        ),
        (
            "Mozilla/5.0 (Linux; Android 11; KFTRWI) AppleWebKit/537.36 (KHTML, like Gecko) \
             Silk/120.0 like Chrome/120.0 Mobile Safari/537.36",
            agent(Tablet, "Android", "Chrome"),
        ),
        (
            "Mozilla/5.0 (Windows Phone 10.0; Lumia 950) AppleWebKit/537.36 Mobile Safari/537.36",
            agent(Phone, "Windows Phone", "Safari"),
        ),
        (
            "Mozilla/5.0 (Windows NT 6.1; Trident/7.0; rv:11.0) like Gecko",
            agent(Desktop, "Windows", "Internet Explorer"),
        ),
        (
            "Mozilla/4.0 (compatible; MSIE 8.0; Windows NT 6.1)",
            agent(Desktop, "Windows", "Internet Explorer"),
        ),
        (
            "Opera/9.80 (X11; Linux i686) Presto/2.12 Version/12.16",
            agent(Desktop, "Linux", "Opera"),
        ),
        (
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chromium/120.0 Safari/537.36",
            agent(Desktop, "Linux", "Chrome"),
        ),
        (
            "Mozilla/5.0 (Linux; Android 13) EdgA/120.0 Mobile",
            agent(Phone, "Android", "Edge"),
        ),
        (
            "Mozilla/5.0 (iPhone) EdgiOS/120.0",
            agent(Phone, "iOS", "Edge"),
        ),
        (
            "Mozilla/5.0 (PlayBook; U; RIM Tablet OS 2.1.0) Safari/536.2",
            agent(Tablet, OTHER, "Safari"),
        ),
        ("Reader (Kindle/3.0)", agent(Tablet, OTHER, OTHER)),
        ("SomeApp/1.0 (Tablet)", agent(Tablet, OTHER, OTHER)),
        ("SomeApp/1.0 Mobile", agent(Phone, OTHER, OTHER)),
        ("Mozilla/5.0 (X11) Thing/1", agent(Desktop, "Linux", OTHER)),
        ("curl/8.5.0", agent(Other, OTHER, OTHER)),
        // A crawler that copies a phone's agent is no phone, as for
        // mobile-only links.
        (
            "Mozilla/5.0 (Linux; Android 6.0.1; Nexus 5X) AppleWebKit/537.36 \
             Chrome/120.0.0.0 Mobile Safari/537.36 (compatible; Googlebot/2.1)",
            agent(Other, "Android", "Chrome"),
        ),
        (
            "Mozilla/5.0 (X11; Linux x86_64) HeadlessChrome/120.0.0.0 Safari/537.36",
            agent(Desktop, "Linux", "Chrome"),
        ),
        ("", agent(Other, OTHER, OTHER)),
    ] {
        assert_eq!(classify(header), expected, "{header}");
    }
    // Only the start of a long agent is read.
    let long = format!("{}iPhone", "a".repeat(USER_AGENT_MAX));
    assert_eq!(classify(&long), agent(Device::Other, OTHER, OTHER));
    let fits = format!("{}iPhone", "a".repeat(USER_AGENT_MAX - 6));
    assert_eq!(classify(&fits), agent(Device::Phone, "iOS", OTHER));
}

#[test]
fn devices_have_names() {
    let names: Vec<&str> = [
        Device::Phone,
        Device::Tablet,
        Device::Desktop,
        Device::Other,
    ]
    .into_iter()
    .map(Device::as_str)
    .collect();
    assert_eq!(names, ["phone", "tablet", "desktop", "other"]);
}

#[test]
fn stored_agents_are_capped_and_clean() {
    assert_eq!(capped_user_agent("  Firefox\t/1\r\n\u{7f} "), "Firefox/1");
    assert_eq!(capped_user_agent(""), "");
    let long = "é".repeat(USER_AGENT_MAX + 10);
    assert_eq!(capped_user_agent(&long).chars().count(), USER_AGENT_MAX);
    // Control characters do not use up the length.
    let padded = format!("{}{}", "\u{1}".repeat(600), "abc");
    assert_eq!(capped_user_agent(&padded), "abc");
}

#[test]
fn browsers_are_told_from_programs() {
    let html = Some("text/html,application/xhtml+xml,*/*;q=0.8");
    assert!(is_browser(Some(FIREFOX_LINUX), html));
    assert!(is_browser(Some(SAFARI_IPHONE), Some("Text/HTML")));
    // No agent, no `Accept`, or one that does not ask for a page.
    assert!(!is_browser(None, html));
    assert!(!is_browser(Some(FIREFOX_LINUX), None));
    assert!(!is_browser(Some(FIREFOX_LINUX), Some("*/*")));
    assert!(!is_browser(Some(FIREFOX_LINUX), Some("application/json")));
    // Programs, also ones that claim a browser's name or ask for a page.
    for program in [
        "curl/8.5.0",
        "WhatsApp/2.23.20.0 A",
        "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)",
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_11_1) AppleWebKit/601.2.4 \
         facebookexternalhit/1.1 Facebot Twitterbot/1.0",
        "Slackbot-LinkExpanding 1.0 (+https://api.slack.com/robots)",
        "Mozilla/5.0 (X11; Linux x86_64) HeadlessChrome/120.0.0.0 Safari/537.36",
        " Mozilla/5.0 (X11; Linux x86_64) Firefox/120.0",
        "",
    ] {
        assert!(!is_browser(Some(program), html), "{program}");
    }
}
