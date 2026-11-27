// SPDX-License-Identifier: AGPL-3.0-or-later

//! The rules of a short link, with no I/O so every one is tested and fuzzed
//! directly: what a slug may be, which target URLs are accepted, and how a
//! slug is generated from random bytes; and what an organization's slug
//! may be.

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

/// Whether the application keeps `slug` for itself.
pub fn is_reserved(slug: &str) -> bool {
    RESERVED
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(slug))
}

/// A slug as typed: 1 to [`SLUG_MAX`] letters, digits, `-` or `_` once
/// trimmed, and not [reserved](RESERVED). Slugs are case-sensitive.
pub fn check_slug(slug: &str) -> Result<String, String> {
    let slug = slug.trim();
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if slug.is_empty() || slug.chars().count() > SLUG_MAX || !slug.chars().all(allowed) {
        Err(format!(
            "must be 1 to {SLUG_MAX} letters, digits, dashes or underscores"
        ))
    } else if is_reserved(slug) {
        Err("is reserved, choose another".into())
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
            "must be {ORGANIZATION_SLUG_MIN} to {ORGANIZATION_SLUG_MAX} lower-case letters, \
             digits or dashes, starting and ending with a letter or digit"
        ))
    } else if is_reserved(&slug) {
        Err("is reserved, choose another".into())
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
/// only serve to disguise where a link goes, and so is a link to `own_host`,
/// which would chain short links and hide the real destination. The host
/// must be ASCII (an international name in its `xn--` form); other
/// characters after it are percent-encoded, so the answer is always a valid
/// `Location` header. The scheme is answered in lower case and the rest as
/// given.
pub fn check_target(target: &str, own_host: &str) -> Result<String, String> {
    let target = target.trim();
    if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("must not contain spaces".into());
    }
    let (scheme, rest) = target
        .split_once("://")
        .filter(|(scheme, _)| {
            scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
        })
        .ok_or("must start with http:// or https://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err("must not contain a user name or password".into());
    }
    let host = host_of(authority);
    let allowed =
        |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']');
    if host.is_empty() || !authority.chars().all(allowed) {
        return Err("must have a valid host (an international name in its xn-- form)".into());
    }
    if host.eq_ignore_ascii_case(host_of(own_host)) {
        return Err("must not point at this service".into());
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
        return Err(format!("must be at most {TARGET_MAX} characters"));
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

#[cfg(test)]
mod tests;
