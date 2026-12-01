// SPDX-License-Identifier: AGPL-3.0-or-later

//! The calls the server makes to other services over HTTP: the single
//! sign-on provider (ADR 0010), when one is configured the CAPTCHA
//! provider (ADR 0020), and DB-IP or MaxMind for a GeoIP database (ADR
//! 0022). One request, one answer: a time limit, a size
//! limit, and no redirect is followed, so an answer comes from the
//! address that was asked or not at all. The one exception is
//! [`fetch_via`], for MaxMind's downloads: one redirect, to the one host
//! named by the caller.

use std::time::Duration;

use axum::body::Bytes;
use axum::http::header::{LOCATION, USER_AGENT};
use axum::http::{HeaderValue, Request, StatusCode, Uri};
use http_body_util::{BodyExt, Full, Limited};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;

/// The `User-Agent` of the server's own downloads: the program and its
/// version, nothing else.
pub(crate) const AGENT: &str = concat!("HyWarp/", env!("CARGO_PKG_VERSION"));

pub(crate) fn fail(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn client() -> Client<hyper_rustls::HttpsConnector<HttpConnector>, Full<Bytes>> {
    let https = hyper_rustls::HttpsConnectorBuilder::new()
        .with_webpki_roots()
        .https_or_http()
        .enable_http1()
        .build();
    Client::builder(TokioExecutor::new()).build(https)
}

/// Sends `request` and reads the answer's body: at most `max` bytes,
/// within `timeout`. Anything but a `2xx` status is an error, a redirect
/// included. The error text never holds the request or its body.
pub(crate) async fn fetch(
    request: Request<Full<Bytes>>,
    timeout: Duration,
    max: usize,
) -> Result<Bytes, String> {
    found(request, timeout, max)
        .await
        .and_then(|body| body.ok_or(format!("the provider answered {}", StatusCode::NOT_FOUND)))
}

/// [`fetch`], with `404` as `None`: for a file that may not be published
/// yet.
pub(crate) async fn found(
    request: Request<Full<Bytes>>,
    timeout: Duration,
    max: usize,
) -> Result<Option<Bytes>, String> {
    tokio::time::timeout(timeout, async {
        let response = client().request(request).await.map_err(fail)?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(format!("the provider answered {}", response.status()));
        }
        Limited::new(response.into_body(), max)
            .collect()
            .await
            .map(|body| Some(body.to_bytes()))
            .map_err(fail)
    })
    .await
    .map_err(fail)
    .and_then(|answer| answer)
}

/// Sends `request` and reads the answer's body, at most `max` bytes,
/// within `timeout`, following one redirect when it leads to `origin`
/// (`scheme://host[:port]`) exactly; the second request carries the
/// `User-Agent` and no other header, so no credential leaves for the
/// other host. A status that is not `2xx` is answered as `Ok(Err)`, for
/// the caller to name. The error text never holds an address's path or
/// query, which for a signed address is a credential.
pub(crate) async fn fetch_via(
    request: Request<Full<Bytes>>,
    origin: &str,
    timeout: Duration,
    max: usize,
) -> Result<Result<Bytes, StatusCode>, String> {
    tokio::time::timeout(timeout, async {
        let client = client();
        let mut response = client.request(request).await.map_err(fail)?;
        if response.status().is_redirection() {
            let mut follow = Request::new(Full::default());
            *follow.uri_mut() = redirect_to(response.headers().get(LOCATION), origin)?;
            follow
                .headers_mut()
                .insert(USER_AGENT, HeaderValue::from_static(AGENT));
            response = client.request(follow).await.map_err(fail)?;
        }
        if !response.status().is_success() {
            return Ok(Err(response.status()));
        }
        Limited::new(response.into_body(), max)
            .collect()
            .await
            .map(|body| Ok(body.to_bytes()))
            .map_err(fail)
    })
    .await
    .map_err(fail)
    .and_then(|answer| answer)
}

/// Where a redirect leads, when that is an absolute address on `origin`.
fn redirect_to(location: Option<&HeaderValue>, origin: &str) -> Result<Uri, String> {
    let uri: Uri = location
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .ok_or("the answer redirected without a usable address")?;
    let host = uri.host().unwrap_or_default().to_string();
    let at = match (uri.scheme_str(), uri.authority()) {
        (Some(scheme), Some(authority)) => format!("{scheme}://{authority}"),
        _ => String::new(),
    };
    if !at.eq_ignore_ascii_case(origin) {
        return Err(format!(
            "the answer redirected to the host '{host}', not the expected one"
        ));
    }
    Ok(uri)
}
