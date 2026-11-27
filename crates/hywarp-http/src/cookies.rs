// SPDX-License-Identifier: AGPL-3.0-or-later

//! The two cookies: `hywarp_session` and, during setup, `hywarp_setup`.

use axum::http::{HeaderMap, HeaderValue, header};

/// The login session cookie.
pub const SESSION: &str = "hywarp_session";
/// The setup wizard cookie.
pub const SETUP: &str = "hywarp_setup";

/// The value of cookie `name` in the request.
pub fn get<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

/// A `Set-Cookie` value: `HttpOnly` always, `Secure` over HTTPS, gone after
/// `max_age` seconds (`0` deletes it).
pub fn set(
    name: &str,
    value: &str,
    path: &str,
    same_site: &str,
    max_age: u64,
    secure: bool,
) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    // Tokens are base64url, so the value is always a valid header.
    HeaderValue::from_str(&format!(
        "{name}={value}; Path={path}; HttpOnly; SameSite={same_site}; Max-Age={max_age}{secure}"
    ))
    .unwrap_or(HeaderValue::from_static(""))
}
