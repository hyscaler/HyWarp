// SPDX-License-Identifier: AGPL-3.0-or-later

//! What a `User-Agent` header says about a visitor, for detailed analytics
//! (docs/adr/0022-detailed-analytics.md): the kind of device, the
//! operating system and the browser. A guess from well-known words in the
//! header, for statistics only; it never decides anything about a request
//! but whether a browser is asked for its screen size.

/// Most characters of a `User-Agent` that are read and kept.
pub const USER_AGENT_MAX: usize = 512;

/// The kind of device a visitor used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    /// A phone.
    Phone,
    /// A tablet.
    Tablet,
    /// A desktop or laptop computer.
    Desktop,
    /// Nothing the header names.
    Other,
}

impl Device {
    /// The name stored and used in the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Device::Phone => "phone",
            Device::Tablet => "tablet",
            Device::Desktop => "desktop",
            Device::Other => "other",
        }
    }
}

/// What is said of a system or browser no rule names.
pub const OTHER: &str = "Other";

/// A visitor's device, operating system and browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Agent {
    /// The kind of device.
    pub device: Device,
    /// The operating system, or [`OTHER`].
    pub system: &'static str,
    /// The browser, or [`OTHER`].
    pub browser: &'static str,
}

/// Words by which a phone or tablet ([`crate::is_mobile`]) says it is a
/// tablet. An iPad also says `Mobile`, so these are looked for first.
const TABLETS: [&str; 4] = ["ipad", "tablet", "kindle", "silk/"];

/// Operating systems by the word that names them; the first match wins, so
/// a phone that also says `Linux` or `Mac OS X` is told apart first.
const SYSTEMS: [(&str, &str); 11] = [
    ("windows phone", "Windows Phone"),
    ("iphone", "iOS"),
    ("ipad", "iOS"),
    ("ipod", "iOS"),
    ("android", "Android"),
    ("cros", "ChromeOS"),
    ("mac os x", "macOS"),
    ("macintosh", "macOS"),
    ("windows", "Windows"),
    ("linux", "Linux"),
    ("x11", "Linux"),
];

/// The systems of desktop and laptop computers.
const DESKTOPS: [&str; 4] = ["ChromeOS", "macOS", "Windows", "Linux"];

/// Browsers by the word that names them; the first match wins. Most
/// browsers also say `Chrome` and `Safari`, so those come last.
const BROWSERS: [(&str, &str); 14] = [
    ("edg/", "Edge"),
    ("edga/", "Edge"),
    ("edgios/", "Edge"),
    ("opr/", "Opera"),
    ("opera", "Opera"),
    ("samsungbrowser/", "Samsung Internet"),
    ("firefox/", "Firefox"),
    ("fxios/", "Firefox"),
    ("crios/", "Chrome"),
    ("chrome/", "Chrome"),
    ("chromium/", "Chrome"),
    ("safari/", "Safari"),
    ("msie ", "Internet Explorer"),
    ("trident/", "Internet Explorer"),
];

/// A `User-Agent` as it is stored: its first [`USER_AGENT_MAX`] characters,
/// without control characters, trimmed.
pub fn capped_user_agent(user_agent: &str) -> String {
    let kept: String = user_agent
        .chars()
        .filter(|c| !c.is_control())
        .take(USER_AGENT_MAX)
        .collect();
    kept.trim().to_string()
}

/// The name in `names` whose word `agent` contains first, or [`OTHER`].
fn named(agent: &str, names: &[(&str, &'static str)]) -> &'static str {
    names
        .iter()
        .find(|(word, _)| agent.contains(word))
        .map_or(OTHER, |(_, name)| name)
}

/// Reads the device, operating system and browser from a `User-Agent`.
/// Only its first [`USER_AGENT_MAX`] characters are read.
///
/// Whether the device is a phone or tablet at all is what
/// [`crate::is_mobile`] says of the agent, the rule mobile-only links go
/// by (docs/adr/0021-mobile-only-links.md), so the two never disagree;
/// here a tablet is then told from a phone. A program is neither.
pub fn classify(user_agent: &str) -> Agent {
    let agent = capped_user_agent(user_agent).to_ascii_lowercase();
    let says = |words: &[&str]| words.iter().any(|word| agent.contains(word));
    let system = named(&agent, &SYSTEMS);
    // An Android tablet is an Android device that does not say `Mobile`.
    let device = if !crate::is_mobile(None, Some(&agent)) {
        if DESKTOPS.contains(&system) {
            Device::Desktop
        } else {
            Device::Other
        }
    } else if says(&TABLETS) || (system == "Android" && !agent.contains("mobi")) {
        Device::Tablet
    } else {
        Device::Phone
    };
    Agent {
        device,
        system,
        browser: named(&agent, &BROWSERS),
    }
}

/// Whether a `User-Agent` and an `Accept` header are those of a web
/// browser opening a page for a person: every browser's agent starts with
/// `Mozilla/`, and a browser that follows a link asks for `text/html`.
/// Crawlers, link previews and command line clients ([`crate::is_bot`])
/// are not, whatever name they claim, and neither is a request without
/// either header.
pub fn is_browser(user_agent: Option<&str>, accept: Option<&str>) -> bool {
    let browser =
        user_agent.is_some_and(|agent| agent.starts_with("Mozilla/") && !crate::is_bot(agent));
    let page = accept.is_some_and(|accept| accept.to_ascii_lowercase().contains("text/html"));
    browser && page
}

#[cfg(test)]
mod tests;
