// SPDX-License-Identifier: AGPL-3.0-or-later

//! The embedded frontend: files by path, `index.html` for every route the
//! frontend handles itself, ETags, and gzip where the client accepts it.

use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hywarp_web::Asset;

fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::ACCEPT_ENCODING)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|coding| coding.trim().split(';').next() == Some("gzip"))
}

/// Answers `GET` and `HEAD` for any path outside the API.
pub(crate) async fn serve(req: Request) -> Response {
    let path = req.uri().path().trim_start_matches('/');
    let asset = match hywarp_web::get(path) {
        Some(asset) => asset,
        // A path whose last part has a dot asks for a file that is not
        // there; anything else is a frontend route.
        None if path
            .rsplit('/')
            .next()
            .is_some_and(|last| last.contains('.')) =>
        {
            return (StatusCode::NOT_FOUND, "Not found").into_response();
        }
        None => hywarp_web::index(),
    };
    respond(asset, req.headers())
}

fn respond(asset: &'static Asset, headers: &HeaderMap) -> Response {
    let cache = if asset.immutable() {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut fixed = vec![
        (header::ETAG, HeaderValue::from_static(asset.etag)),
        (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
        (header::VARY, HeaderValue::from_static("Accept-Encoding")),
    ];
    let fresh = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|tags| tags.split(',').any(|tag| tag.trim() == asset.etag));
    if fresh {
        return (StatusCode::NOT_MODIFIED, fixed_headers(fixed)).into_response();
    }
    fixed.push((
        header::CONTENT_TYPE,
        HeaderValue::from_static(asset.content_type),
    ));
    let body = match asset.gzip.filter(|_| accepts_gzip(headers)) {
        Some(gz) => {
            fixed.push((header::CONTENT_ENCODING, HeaderValue::from_static("gzip")));
            gz
        }
        None => asset.bytes,
    };
    (fixed_headers(fixed), body).into_response()
}

fn fixed_headers(pairs: Vec<(header::HeaderName, HeaderValue)>) -> HeaderMap {
    pairs.into_iter().collect()
}
