// SPDX-License-Identifier: AGPL-3.0-or-later

//! The frontend build, embedded at compile time by `build.rs` (ADR 0002).

/// One embedded file.
#[derive(Debug, PartialEq, Eq)]
pub struct Asset {
    /// Its path under the build folder, `/`-separated, no leading slash.
    pub path: &'static str,
    /// Its `Content-Type`.
    pub content_type: &'static str,
    /// Its bytes.
    pub bytes: &'static [u8],
    /// Its gzipped bytes, for text files where that is smaller.
    pub gzip: Option<&'static [u8]>,
    /// A strong, quoted ETag.
    pub etag: &'static str,
}

impl Asset {
    /// Whether its name carries a content hash (Vite puts those under
    /// `assets/`), so browsers may cache it forever.
    pub fn immutable(&self) -> bool {
        self.path.starts_with("assets/")
    }
}

/// Every file, sorted by path.
pub const ASSETS: &[Asset] = include!(concat!(env!("OUT_DIR"), "/assets.rs"));

/// Whether the real frontend was embedded rather than the notice page.
pub const BUILT: bool = include!(concat!(env!("OUT_DIR"), "/built.rs"));

/// The file at `path` (no leading slash).
pub fn get(path: &str) -> Option<&'static Asset> {
    ASSETS
        .binary_search_by(|asset| asset.path.cmp(path))
        .ok()
        .and_then(|i| ASSETS.get(i))
}

/// `index.html`, served for every route the frontend handles.
pub fn index() -> &'static Asset {
    // build.rs always embeds an index.html, the notice page at least.
    get("index.html").unwrap_or(&NOT_BUILT)
}

static NOT_BUILT: Asset = Asset {
    path: "index.html",
    content_type: "text/html; charset=utf-8",
    bytes: b"frontend not built",
    gzip: None,
    etag: "\"none\"",
};

#[cfg(test)]
mod tests;
