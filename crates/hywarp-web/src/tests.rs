// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[test]
fn index_and_lookup() {
    let index = index();
    assert_eq!(index.path, "index.html");
    assert_eq!(index.content_type, "text/html; charset=utf-8");
    assert!(index.etag.starts_with('"') && index.etag.ends_with('"'));
    assert!(!index.immutable());
    assert_eq!(get("index.html"), Some(index));
    assert_eq!(get("no/such/file.js"), None);
    assert!(
        ASSETS
            .windows(2)
            .all(|w| w.first().map(|a| a.path) < w.get(1).map(|b| b.path))
    );
    if BUILT {
        assert!(ASSETS.iter().any(Asset::immutable));
    } else {
        assert!(String::from_utf8_lossy(index.bytes).contains("Frontend not built"));
    }
    assert_eq!(NOT_BUILT.bytes, b"frontend not built");
}

#[test]
fn gzip_is_smaller() {
    for asset in ASSETS {
        if let Some(gz) = asset.gzip {
            assert!(gz.len() < asset.bytes.len(), "{}", asset.path);
        }
    }
}
