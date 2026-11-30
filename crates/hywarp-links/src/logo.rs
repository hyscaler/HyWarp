// SPDX-License-Identifier: AGPL-3.0-or-later

//! What an uploaded organization logo is, told from its first bytes alone
//! (docs/adr/0023-organization-switcher-and-settings.md). The name and the
//! `Content-Type` an upload came with are the sender's word and are never
//! read. Only raster formats pass: an SVG is a document that can carry
//! scripts, so it is refused like any other text.

/// Largest logo, in bytes.
pub const LOGO_MAX: usize = 256 * 1024;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG: &[u8] = b"\xff\xd8\xff";

/// The image formats a logo may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogoType {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// WebP.
    Webp,
}

impl LogoType {
    /// Every format, for looking one up by its content type.
    pub const ALL: [LogoType; 3] = [LogoType::Png, LogoType::Jpeg, LogoType::Webp];

    /// The `Content-Type` a logo of this format is served with.
    pub fn content_type(self) -> &'static str {
        match self {
            LogoType::Png => "image/png",
            LogoType::Jpeg => "image/jpeg",
            LogoType::Webp => "image/webp",
        }
    }

    /// The format with this content type, as [`LogoType::content_type`]
    /// wrote it.
    pub fn from_content_type(content_type: &str) -> Option<LogoType> {
        LogoType::ALL
            .into_iter()
            .find(|kind| kind.content_type() == content_type)
    }
}

/// The format `bytes` start as: a PNG signature followed by its header
/// chunk, a JPEG start marker, or a RIFF container holding WebP. `None`
/// for everything else, and for anything over [`LOGO_MAX`] or empty.
pub fn logo_type(bytes: &[u8]) -> Option<LogoType> {
    if bytes.len() > LOGO_MAX {
        return None;
    }
    let at = |from: usize, to: usize| bytes.get(from..to).unwrap_or_default();
    if bytes.starts_with(PNG) && at(12, 16) == b"IHDR" {
        Some(LogoType::Png)
    } else if bytes.starts_with(JPEG) {
        Some(LogoType::Jpeg)
    } else if bytes.starts_with(b"RIFF") && at(8, 12) == b"WEBP" && at(12, 15) == b"VP8" {
        Some(LogoType::Webp)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
