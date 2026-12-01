// SPDX-License-Identifier: AGPL-3.0-or-later

//! The page a mobile-only link answers anything but a phone or tablet
//! (docs/adr/0021-mobile-only-links.md): the QR code of its short address
//! and the address itself, centred, to scan or to copy.
//!
//! The page never shows the destination or the link's title and has no
//! link to follow. Its one script is a constant that copies the address
//! the page shows, allowed by its hash alone; without it the address is
//! still there to select.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::links::{escape, page_style};

/// The script of the QR page. It reads the address back from the page, so
/// no part of it is ever written into script, and shows the Copy button
/// only where the browser can copy. [`PHONE_CSP`] holds its SHA-256, so a
/// change here needs one there.
pub(crate) const PHONE_SCRIPT: &str = r#"(function(){var b=document.getElementById("copy"),s=document.getElementById("copied"),a=document.getElementById("address").textContent,c=navigator.clipboard;if(!c||!b)return;b.hidden=false;b.addEventListener("click",function(){c.writeText(a).then(function(){b.textContent="Copied";s.textContent="Address copied";setTimeout(function(){b.textContent="Copy";s.textContent=""},2000)},function(){s.textContent="Copying is not allowed here. Select the address instead."})})})();"#;

/// The QR page's Content Security Policy: nothing loads, and the one
/// script runs.
pub(crate) const PHONE_CSP: &str = "default-src 'none'; \
     script-src 'sha256-FUqk4mJnU08OwU0jN8vynwv05GYDepyid2jbQVVgOhU='; \
     style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The styles the QR page adds to the shared ones: the card centred in the
/// window both ways, the code and the address centred in the card, and the
/// mark of the dashboard above them. The Copy button is 44px tall to tap,
/// and stays hidden until the script finds a clipboard.
const PHONE_STYLE: &str = "\
    body{box-sizing:border-box;min-height:100vh;min-height:100dvh;display:flex;\
    align-items:center;justify-content:center;padding:1rem}\
    main{width:100%;max-width:26rem;text-align:center}\
    .mark{display:block;width:2.5rem;height:2.5rem;margin:.25rem auto .75rem}\
    .mark rect{fill:var(--primary)}.mark path{stroke:var(--on-primary)}\
    .qr{max-width:17rem;margin:1.25rem auto}\
    .address{display:flex;flex-wrap:wrap;align-items:center;justify-content:center;\
    gap:.5rem;margin:.75rem 0 .25rem}\
    .address .target{margin:0;padding:.5rem .75rem;background:var(--bg);\
    border:1px solid var(--border);border-radius:.5rem;-webkit-user-select:all;user-select:all}\
    .copy{box-sizing:border-box;min-height:2.75rem;min-width:5.5rem;padding:0 1rem;font:inherit;\
    font-weight:600;background:var(--primary);color:var(--on-primary);border:0;\
    border-radius:.5rem;cursor:pointer}\
    .copy[hidden]{display:none}\
    .copy:focus-visible{outline:2px solid var(--primary);outline-offset:2px}\
    .sr{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}";

/// The HyWarp mark, drawn in the page's colours; decoration only.
const MARK: &str = "<svg class=\"mark\" viewBox=\"0 0 32 32\" aria-hidden=\"true\">\
    <rect width=\"32\" height=\"32\" rx=\"8\"/>\
    <path d=\"M10.5 8.5v15M21.5 8.5v15M10.5 18.5c5.5 0 5.5-5 11-5\" fill=\"none\" \
    stroke-width=\"3\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>";

/// The QR page of the short address `url`: its code, drawn in the page
/// black on white in light and dark alike so a camera reads it, and the
/// address as text with a Copy button. It loads nothing, is never cached,
/// sends no referrer and counts no click.
pub(crate) fn phone_page(url: &str) -> Response {
    let code = match crate::qr::inline(url) {
        Ok(code) => code,
        Err(err) => return err.into_response(),
    };
    let address = escape(url);
    let page = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n\
         <meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"robots\" content=\"noindex\">\n<title>Open this link on a phone or tablet</title>\n\
         <style>{style}{PHONE_STYLE}</style>\n</head>\n<body>\n<main>\n\
         {MARK}\n\
         <h1>Open this link on a phone or tablet</h1>\n\
         <div class=\"qr\" role=\"img\" aria-label=\"QR code of {address}\">{code}</div>\n\
         <p class=\"note\">Scan the code with its camera, or open this address in its browser:</p>\n\
         <div class=\"address\">\n<p class=\"target\" id=\"address\">{address}</p>\n\
         <button type=\"button\" class=\"copy\" id=\"copy\" hidden>Copy</button>\n</div>\n\
         <p class=\"sr\" id=\"copied\" role=\"status\" aria-live=\"polite\"></p>\n\
         </main>\n<script>{PHONE_SCRIPT}</script>\n</body>\n</html>\n",
        style = page_style!(),
    );
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(PHONE_CSP),
            ),
            (
                header::REFERRER_POLICY,
                HeaderValue::from_static("no-referrer"),
            ),
        ],
        page,
    )
        .into_response()
}
