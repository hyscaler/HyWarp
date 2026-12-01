// SPDX-License-Identifier: AGPL-3.0-or-later

//! The rules of a short link, with no I/O so every one is tested and fuzzed
//! directly: what a slug may be, which target URLs are accepted, and how a
//! slug is generated from random bytes; what an organization's slug may
//! be; and which hosts site admins block. [`csv`] reads and writes the CSV
//! of link imports and exports, [`agent`] reads a visitor's device, system
//! and browser from a `User-Agent`, and [`logo`] tells what an uploaded logo
//! is.

pub mod agent;
pub mod csv;
pub mod logo;

/// Longest slug, in characters.
pub const SLUG_MAX: usize = 64;

/// Longest target URL, in bytes. Browsers and proxies handle more, but a
/// short link to something longer is not what this is for.
pub const TARGET_MAX: usize = 2048;

/// How many characters a generated slug has: 32^7, about 34 billion slugs.
pub const GENERATED_LEN: usize = 7;

/// The characters of generated slugs: digits and lower-case letters without
/// `0`, `1`, `l` and `o`, which are easily misread. 32 of them, so one byte
/// masked to five bits picks one with no bias.
const ALPHABET: &[u8; 32] = b"23456789abcdefghijkmnpqrstuvwxyz";

/// First path segments the application itself answers, or may answer
/// later: a slug never takes one. Compared without regard to case.
pub const RESERVED: &[&str] = &[
    "401",
    "403",
    "404",
    "500",
    "503",
    "about",
    "admin",
    "api",
    "assets",
    "audit",
    "dashboard",
    "docs",
    "forgot-password",
    "healthz",
    "help",
    "images",
    "installation",
    "invite",
    "invites",
    "links",
    "login",
    "logout",
    "metrics",
    "organization",
    "organizations",
    "orgs",
    "otp",
    "privacy",
    "readyz",
    "reset-password",
    "settings",
    "sign-in",
    "sign-out",
    "sign-up",
    "static",
    "terms",
    "tokens",
    "users",
    "verify-email",
    "workspaces",
];

/// What a slug the application keeps for itself is answered with.
pub const SLUG_RESERVED: &str = "This slug is reserved. Choose another.";

/// Whether the application keeps `slug` for itself.
pub fn is_reserved(slug: &str) -> bool {
    RESERVED
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(slug))
}

/// Reserved names the application answers nothing under, kept for an
/// installation's own pages in its public folder
/// (docs/adr/0027-public-pages.md): `public/privacy/index.html` answers
/// `/privacy`. Every other reserved name is the application's.
pub const PAGE_NAMES: &[&str] = &["about", "docs", "help", "privacy", "static", "terms"];

/// Whether the application answers paths whose first segment is `name`
/// itself, so a file of the public folder never takes them: every
/// reserved name but the [`PAGE_NAMES`], without regard to case.
pub fn is_app_path(name: &str) -> bool {
    is_reserved(name)
        && !PAGE_NAMES
            .iter()
            .any(|page| page.eq_ignore_ascii_case(name))
}

/// Longest request path the public folder is asked for, in bytes.
pub const PUBLIC_PATH_MAX: usize = 1024;

/// Most segments of a request path the public folder is asked for.
pub const PUBLIC_DEPTH_MAX: usize = 16;

/// Longest name of a file or folder the public folder serves, in bytes.
pub const PUBLIC_NAME_MAX: usize = 255;

/// Names Windows gives to devices in every folder, whatever follows a dot.
const DEVICE_NAMES: &[&str] = &["con", "prn", "aux", "nul", "conin$", "conout$"];

/// Whether `name` may name a file or folder served from the public folder:
/// 1 to [`PUBLIC_NAME_MAX`] ASCII letters, digits, `.`, `-` or `_`, neither
/// starting nor ending with a dot, and no Windows device name. So no
/// dotfile, `..`, separator, drive letter, stream name (`:`), short name
/// (`~`), percent escape or NUL ever reaches the file system.
pub fn is_public_name(name: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    let stem = name.split('.').next().unwrap_or_default();
    !name.is_empty()
        && name.len() <= PUBLIC_NAME_MAX
        && name.chars().all(allowed)
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !is_device(stem)
}

/// Whether `stem` is a name Windows keeps for a device: `con`, `nul`,
/// `com1` and the like, in any case.
fn is_device(stem: &str) -> bool {
    let lower = stem.to_ascii_lowercase();
    let numbered = ["com", "lpt"].iter().any(|prefix| {
        lower
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.len() == 1 && rest.chars().all(|c| c.is_ascii_digit()))
    });
    numbered || DEVICE_NAMES.contains(&lower.as_str())
}

/// A request path as the public folder reads it: its segments, each a
/// [public name](is_public_name), and whether it ends with `/` (a folder's
/// `index.html`). `None` for anything else: no segment, an empty one
/// (`//`), more than [`PUBLIC_DEPTH_MAX`] of them, or more than
/// [`PUBLIC_PATH_MAX`] bytes. The path is taken as sent, never decoded,
/// so a percent escape is refused rather than read.
pub fn public_path(path: &str) -> Option<(Vec<&str>, bool)> {
    let rest = path
        .strip_prefix('/')
        .filter(|_| path.len() <= PUBLIC_PATH_MAX)?;
    let (body, folder) = rest
        .strip_suffix('/')
        .map_or((rest, false), |body| (body, true));
    let segments: Vec<&str> = body.split('/').collect();
    (segments.len() <= PUBLIC_DEPTH_MAX && segments.iter().all(|name| is_public_name(name)))
        .then_some((segments, folder))
}

/// A slug as typed: 1 to [`SLUG_MAX`] letters, digits, `-` or `_` once
/// trimmed, and not [reserved](RESERVED). Slugs are case-sensitive.
pub fn check_slug(slug: &str) -> Result<String, String> {
    let slug = slug.trim();
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if slug.is_empty() || slug.chars().count() > SLUG_MAX || !slug.chars().all(allowed) {
        Err(format!(
            "Use 1 to {SLUG_MAX} letters, digits, dashes or underscores."
        ))
    } else if is_reserved(slug) {
        Err(SLUG_RESERVED.into())
    } else {
        Ok(slug.to_string())
    }
}

/// Shortest organization slug, in characters.
pub const ORGANIZATION_SLUG_MIN: usize = 3;

/// Longest organization slug, in characters.
pub const ORGANIZATION_SLUG_MAX: usize = 40;

/// An organization's slug as typed: lower-cased and trimmed,
/// [`ORGANIZATION_SLUG_MIN`] to [`ORGANIZATION_SLUG_MAX`] lower-case
/// letters, digits or `-`, starting and ending with a letter or digit, and
/// not [reserved](RESERVED), so it can name a path one day.
pub fn check_organization_slug(slug: &str) -> Result<String, String> {
    let slug = slug.trim().to_ascii_lowercase();
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    let length = slug.chars().count();
    if !(ORGANIZATION_SLUG_MIN..=ORGANIZATION_SLUG_MAX).contains(&length)
        || !slug.chars().all(allowed)
        || slug.starts_with('-')
        || slug.ends_with('-')
    {
        Err(format!(
            "Use {ORGANIZATION_SLUG_MIN} to {ORGANIZATION_SLUG_MAX} lower-case letters, \
             digits or dashes. Start and end with a letter or digit."
        ))
    } else if is_reserved(&slug) {
        Err(SLUG_RESERVED.into())
    } else {
        Ok(slug)
    }
}

/// A slug made from an organization's name: its ASCII letters and digits
/// lower-cased, every other run of characters one `-`, at most
/// [`ORGANIZATION_SLUG_MAX`] characters. It may still fail
/// [`check_organization_slug`], for a name with too few letters or digits.
pub fn organization_slug_from(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.chars().take(ORGANIZATION_SLUG_MAX).collect();
    slug.trim_end_matches('-').to_string()
}

/// A slug made from random bytes, one character per byte.
pub fn generate_slug(bytes: &[u8; GENERATED_LEN]) -> String {
    bytes
        .iter()
        .map(|byte| {
            ALPHABET
                .get(usize::from(byte & 31))
                .map_or('2', |c| char::from(*c))
        })
        .collect()
}

/// A target URL: `http` or `https`, a host, and anything after it, at most
/// [`TARGET_MAX`] bytes, with no spaces or control characters. Credentials
/// in the URL (`https://bank.example@evil.example`) are refused, since they
/// only serve to disguise where a link goes, and so is a link to one of
/// `own_hosts`, which would chain short links and hide the real destination. The host
/// must be ASCII (an international name in its `xn--` form); other
/// characters after it are percent-encoded, so the answer is always a valid
/// `Location` header. The scheme is answered in lower case and the rest as
/// given.
pub fn check_target(target: &str, own_hosts: &[&str]) -> Result<String, String> {
    let target = target.trim();
    if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("The destination cannot contain spaces.".into());
    }
    let (scheme, rest) = target
        .split_once("://")
        .filter(|(scheme, _)| {
            scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
        })
        .ok_or("The destination must start with http:// or https://.")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err("Remove the user name and password from the destination.".into());
    }
    let host = host_of(authority);
    let allowed =
        |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']');
    if host.is_empty() || !authority.chars().all(allowed) {
        return Err(
            "The destination needs a valid host. Write an international name in its xn-- form."
                .into(),
        );
    }
    if own_hosts
        .iter()
        .any(|own| host.eq_ignore_ascii_case(host_of(own)))
    {
        return Err(
            "The destination cannot point at this service. Use the address it leads to.".into(),
        );
    }
    let mut url = format!("{}://", scheme.to_ascii_lowercase());
    for c in rest.chars() {
        if c.is_ascii() {
            url.push(c);
        } else {
            let mut bytes = [0; 4];
            for byte in c.encode_utf8(&mut bytes).bytes() {
                url.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    if url.len() > TARGET_MAX {
        return Err(format!("Use at most {TARGET_MAX} characters."));
    }
    Ok(url)
}

/// The host of an authority (`host`, `host:port`, `[v6]` or `[v6]:port`),
/// without a trailing dot.
fn host_of(authority: &str) -> &str {
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    host.strip_suffix('.').unwrap_or(host)
}

/// The host part of a public URL such as `https://hywarp.example:8443`.
pub fn public_host(public_url: &str) -> &str {
    let rest = public_url
        .split_once("://")
        .map_or(public_url, |(_, rest)| rest);
    host_of(rest.split('/').next().unwrap_or_default())
}

/// Longest host name, in bytes (RFC 1035).
pub const HOST_MAX: usize = 253;

/// The host a click came from, taken from a `Referer` header: only the host
/// is kept, lower-cased, never the path, query, port or credentials. `None`
/// when the header is not an `http` or `https` URL with a plain DNS host
/// name (an IP address, a name with odd characters, one over
/// [`HOST_MAX`]) or when it names `own_host`, since a click from the
/// dashboard says nothing about where people found the link.
pub fn referrer_host(referrer: &str, own_host: &str) -> Option<String> {
    let (_, rest) = referrer.trim().split_once("://").filter(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
    })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return None;
    }
    let host = host_of(authority).to_ascii_lowercase();
    if !is_host_name(&host) || host.eq_ignore_ascii_case(host_of(own_host)) {
        None
    } else {
        Some(host)
    }
}

/// Whether `host` is a plain DNS host name in lower case: labels of 1 to
/// 63 letters, digits or `-`, not starting or ending with `-`, at most
/// [`HOST_MAX`] bytes, and not an IPv4 address.
fn is_host_name(host: &str) -> bool {
    let label = |label: &str| {
        (1..=63).contains(&label.len())
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    // A numeric last label is an IPv4 address (or nothing a name can be).
    let numeric = host
        .rsplit('.')
        .next()
        .is_some_and(|last| last.chars().all(|c| c.is_ascii_digit()));
    host.len() <= HOST_MAX && !numeric && host.split('.').all(label)
}

/// A blocked host pattern as typed by a site admin
/// (docs/adr/0016-abuse-controls.md): a host name, trimmed and lower-cased,
/// without a trailing dot, in ASCII (an international name in its `xn--`
/// form). It blocks that host and every host below it.
pub fn check_host_pattern(pattern: &str) -> Result<String, String> {
    let host = pattern.trim().to_ascii_lowercase();
    let host = host.strip_suffix('.').unwrap_or(&host);
    if is_host_name(host) {
        Ok(host.to_string())
    } else {
        Err(
            "Enter a host name such as example.com. Write an international name in its xn-- form."
                .into(),
        )
    }
}

/// The host of a target URL, as [`check_target`] accepts them: lower-cased,
/// without port, brackets or a trailing dot.
pub fn target_host(target: &str) -> String {
    let rest = target.split_once("://").map_or(target, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or_default();
    host_of(authority).to_ascii_lowercase()
}

/// The blocked hosts, held in memory so the redirect never asks the
/// database (docs/adr/0016-abuse-controls.md). A pattern blocks its host
/// and every subdomain: `example.com` blocks `example.com` and
/// `a.b.example.com`, not `badexample.com`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blocklist {
    hosts: std::collections::HashSet<String>,
}

impl Blocklist {
    /// A blocklist of these patterns; ones [`check_host_pattern`] refuses
    /// are left out.
    pub fn new<S: AsRef<str>>(patterns: impl IntoIterator<Item = S>) -> Blocklist {
        Blocklist {
            hosts: patterns
                .into_iter()
                .filter_map(|pattern| check_host_pattern(pattern.as_ref()).ok())
                .collect(),
        }
    }

    /// Whether a pattern covers `host`: one lookup per label.
    pub fn blocks_host(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        let mut rest = host.strip_suffix('.').unwrap_or(&host);
        loop {
            if self.hosts.contains(rest) {
                return true;
            }
            match rest.split_once('.') {
                Some((_, parent)) => rest = parent,
                None => return false,
            }
        }
    }

    /// Whether a pattern covers the host of `target`.
    pub fn blocks(&self, target: &str) -> bool {
        self.blocks_host(&target_host(target))
    }
}

/// Whether a `User-Agent` looks like a program rather than a person: no
/// agent at all, or one naming a crawler, a link preview fetcher or a
/// command line client. A guess for the statistics, never a security
/// decision; the agent itself is not kept.
pub fn is_bot(user_agent: &str) -> bool {
    const MARKERS: [&str; 14] = [
        "bot",
        "crawl",
        "spider",
        "slurp",
        "preview",
        "fetch",
        "curl",
        "wget",
        "python",
        "go-http-client",
        "java/",
        "headless",
        "monitor",
        "facebookexternalhit",
    ];
    let agent: String = user_agent.chars().take(512).collect();
    let agent = agent.trim().to_ascii_lowercase();
    agent.is_empty() || MARKERS.iter().any(|marker| agent.contains(marker))
}

/// Whether a request comes from a phone or tablet, for mobile-only links
/// (docs/adr/0021-mobile-only-links.md), from two request headers: `hint`
/// is `Sec-CH-UA-Mobile` and `user_agent` is `User-Agent`. No agent, or
/// one that [`is_bot`], is never mobile, whatever the hint says: a link
/// preview fetcher that copies a phone's agent is not sent on. After that
/// a hint of `?1` settles it. Any other hint settles nothing, since
/// Android tablets send `?0`, and the agent decides: Android, an iPhone,
/// iPad or iPod, or a browser that calls itself mobile or a tablet. Only
/// the first 512 characters of the agent are read. A guess from what the
/// client says about itself, never an access control.
pub fn is_mobile(hint: Option<&str>, user_agent: Option<&str>) -> bool {
    const MARKERS: [&str; 10] = [
        "android",
        "iphone",
        "ipad",
        "ipod",
        "mobile",
        "tablet",
        "opera mini",
        "blackberry",
        "kindle",
        "silk/",
    ];
    let Some(agent) = user_agent.filter(|agent| !is_bot(agent)) else {
        return false;
    };
    if hint.is_some_and(|hint| hint.trim() == "?1") {
        return true;
    }
    let agent: String = agent.chars().take(512).collect();
    let agent = agent.to_ascii_lowercase();
    MARKERS.iter().any(|marker| agent.contains(marker))
}

/// A day number (days since 1970-01-01, UTC) as `YYYY-MM-DD`.
pub fn day_label(day: i64) -> String {
    // Howard Hinnant's civil-from-days, on days counted from 0000-03-01.
    let z = day.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era
        .saturating_add(era.saturating_mul(400))
        .saturating_add(i64::from(month <= 2));
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

/// The day number of a Unix time.
pub fn day_of(unix_seconds: i64) -> i64 {
    unix_seconds.div_euclid(86_400)
}

/// A Unix time as ISO 8601 in UTC, `YYYY-MM-DDTHH:MM:SSZ`.
pub fn utc_label(unix_seconds: i64) -> String {
    let seconds = unix_seconds.rem_euclid(86_400);
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        day_label(day_of(unix_seconds)),
        seconds / 3_600,
        seconds % 3_600 / 60,
        seconds % 60
    )
}

/// The day number of a date, the inverse of [`day_label`] (Howard
/// Hinnant's days-from-civil).
fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Days in a month of a year.
fn month_days(year: i64, month: i64) -> i64 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A number of exactly `count` ASCII digits.
fn digits(text: &str, count: usize) -> Option<i64> {
    if text.len() == count && text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

/// A date and time in UTC as people and spreadsheets write it, in Unix
/// seconds: `YYYY-MM-DD`, then optionally `T` (or a space) and `HH:MM` or
/// `HH:MM:SS`, then optionally `Z` or `+00:00`. A date alone is its
/// midnight. Years 1970 to 9999; other offsets are refused rather than
/// guessed at.
pub fn parse_utc(text: &str) -> Option<i64> {
    let text = text.trim();
    let text = text
        .strip_suffix(['Z', 'z'])
        .or_else(|| text.strip_suffix("+00:00"))
        .unwrap_or(text);
    let (date, time) = match text.split_once(['T', 't', ' ']) {
        Some((date, time)) => (date, Some(time)),
        None => (text, None),
    };
    // A split always has a first part.
    let mut date = date.split('-');
    let year = digits(date.next().unwrap_or_default(), 4)?;
    let month = digits(date.next()?, 2)?;
    let day = digits(date.next()?, 2)?;
    let (hour, minute, second) = match time {
        Some(time) => {
            let mut time = time.split(':');
            let hour = digits(time.next().unwrap_or_default(), 2)?;
            let minute = digits(time.next()?, 2)?;
            let second = time.next().map_or(Some(0), |second| digits(second, 2))?;
            time.next().is_none().then_some((hour, minute, second))?
        }
        None => (0, 0, 0),
    };
    let valid = date.next().is_none()
        && year >= 1970
        && (1..=12).contains(&month)
        && (1..=month_days(year, month)).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    valid.then(|| day_number(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Whether a link redirects (docs/adr/0015-link-expiry.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkStatus {
    /// It redirects.
    Active,
    /// Its expiry has passed.
    Expired,
    /// Someone switched it off.
    Disabled,
    /// A site admin took it down (docs/adr/0016-abuse-controls.md).
    TakenDown,
    /// A site admin blocked its target's host
    /// (docs/adr/0016-abuse-controls.md).
    Blocked,
}

impl LinkStatus {
    /// The name the API uses.
    pub fn as_str(self) -> &'static str {
        match self {
            LinkStatus::Active => "active",
            LinkStatus::Expired => "expired",
            LinkStatus::Disabled => "disabled",
            LinkStatus::TakenDown => "taken_down",
            LinkStatus::Blocked => "blocked",
        }
    }
}

/// The status of a link at `now` (Unix seconds), `blocked` when the
/// blocklist blocks its target: a takedown wins over blocked, blocked over
/// disabled, disabled over expired, and a link expires at the second its
/// `expires_at` names.
pub fn link_status(
    taken_down_at: Option<i64>,
    blocked: bool,
    expires_at: Option<i64>,
    disabled_at: Option<i64>,
    now: i64,
) -> LinkStatus {
    if taken_down_at.is_some() {
        LinkStatus::TakenDown
    } else if blocked {
        LinkStatus::Blocked
    } else if disabled_at.is_some() {
        LinkStatus::Disabled
    } else if expires_at.is_some_and(|expires_at| expires_at <= now) {
        LinkStatus::Expired
    } else {
        LinkStatus::Active
    }
}

/// Longest tag name, in characters.
pub const TAG_MAX: usize = 32;

/// Most tags one link has.
pub const TAGS_PER_LINK_MAX: usize = 10;

/// A tag name as typed: 1 to [`TAG_MAX`] characters once trimmed, with no
/// control characters (so a name never breaks a line or a header). Tags
/// keep their case, but are compared by [`tag_key`].
pub fn check_tag(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > TAG_MAX || name.chars().any(char::is_control) {
        Err(format!(
            "Use 1 to {TAG_MAX} characters, without control characters."
        ))
    } else {
        Ok(name.to_string())
    }
}

/// Longest description of an organization, in characters.
pub const DESCRIPTION_MAX: usize = 280;

/// An organization's description as typed: at most [`DESCRIPTION_MAX`]
/// characters once trimmed, on one line, with no control characters.
/// Empty is allowed: an organization may say nothing about itself.
pub fn check_description(description: &str) -> Result<String, String> {
    let description = description.trim();
    if description.chars().count() > DESCRIPTION_MAX || description.chars().any(char::is_control) {
        Err(format!(
            "Use at most {DESCRIPTION_MAX} characters on one line."
        ))
    } else {
        Ok(description.to_string())
    }
}

/// What tag names are compared by: the name lower-cased, so `Promo` and
/// `promo` are one tag.
pub fn tag_key(name: &str) -> String {
    name.to_lowercase()
}

/// The tags sent for one link, each checked by [`check_tag`], without
/// repeats (the first spelling of a name wins), at most
/// [`TAGS_PER_LINK_MAX`] of them.
pub fn check_tags(names: &[String]) -> Result<Vec<String>, String> {
    let mut checked: Vec<String> = Vec::new();
    for name in names {
        let name = check_tag(name)?;
        let key = tag_key(&name);
        if !checked.iter().any(|seen| tag_key(seen) == key) {
            checked.push(name);
        }
    }
    if checked.len() > TAGS_PER_LINK_MAX {
        Err(format!("A link has at most {TAGS_PER_LINK_MAX} tags."))
    } else {
        Ok(checked)
    }
}

#[cfg(test)]
mod tests;
