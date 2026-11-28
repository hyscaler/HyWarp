// SPDX-License-Identifier: AGPL-3.0-or-later

//! QR codes of short links, drawn as SVG.

use axum::http::header;
use axum::response::{IntoResponse, Response};
use qrcode::QrCode;
use qrcode::render::svg;

use crate::ApiError;

/// Smallest side of the image, in SVG units; it scales to any size.
const SIDE: u32 = 256;

/// The QR code of `text` as an SVG document, with its quiet zone; an error
/// when `text` is too long for a code.
pub(crate) fn svg(text: &str) -> Result<String, ApiError> {
    let code = QrCode::new(text.as_bytes()).map_err(|_| ApiError::internal("no QR code"))?;
    Ok(code
        .render::<svg::Color>()
        .min_dimensions(SIDE, SIDE)
        .quiet_zone(true)
        .build())
}

/// The answer carrying the QR code of `text`: private to the browser, and
/// locked down so the image can run nothing if it is opened on its own.
pub(crate) fn response(text: &str) -> Result<Response, ApiError> {
    Ok((
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "private"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox",
            ),
        ],
        svg(text)?,
    )
        .into_response())
}

#[cfg(test)]
mod tests;
