// SPDX-License-Identifier: AGPL-3.0-or-later

//! The calls the server makes to other services over HTTP: the single
//! sign-on provider (ADR 0010), when one is configured the CAPTCHA
//! provider (ADR 0020), and DB-IP for its free GeoIP database (ADR 0022).
//! One request, one answer: a time limit, a size
//! limit, and no redirect is ever followed, so an answer comes from the
//! address that was asked or not at all.

use std::time::Duration;

use axum::body::Bytes;
use axum::http::{Request, StatusCode};
use http_body_util::{BodyExt, Full, Limited};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;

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
