// SPDX-License-Identifier: AGPL-3.0-or-later

//! Embeds the frontend build (`frontend/dist`, or the folder named by
//! `HYWARP_FRONTEND_DIST`) into the binary. Text files over 1 KiB are also
//! gzipped here, once, so the server never compresses at run time. Each file
//! gets a strong ETag from its SHA-256.
//!
//! Without a build, a notice page is embedded instead so `cargo build`
//! works without Node; `HYWARP_REQUIRE_FRONTEND=1` (set by the release
//! script) turns that into an error.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

const DIST_ENV: &str = "HYWARP_FRONTEND_DIST";
const REQUIRE_ENV: &str = "HYWARP_REQUIRE_FRONTEND";

const PLACEHOLDER: &str = "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Frontend not built</title></head>\n<body><h1>Frontend not built</h1><p>This binary was built without the frontend. Run <code>npm ci &amp;&amp; npm run build</code> in <code>frontend/</code>, then build the binary again. The API under <code>/api/v1</code> works regardless.</p></body></html>\n";

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn compressible(content_type: &str) -> bool {
    content_type.starts_with("text/")
        || content_type.starts_with("application/json")
        || content_type.starts_with("application/manifest")
        || content_type == "image/svg+xml"
        || content_type == "application/wasm"
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-env-changed={DIST_ENV}");
    println!("cargo::rerun-if-env-changed={REQUIRE_ENV}");
    let manifest = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR")
            .ok_or_else(|| io::Error::other("no CARGO_MANIFEST_DIR"))?,
    );
    let out_dir =
        PathBuf::from(std::env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("no OUT_DIR"))?);
    let dist = std::env::var_os(DIST_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../frontend/dist"));
    println!("cargo::rerun-if-changed={}", dist.display());

    let mut paths = Vec::new();
    let built = dist.join("index.html").is_file();
    if built {
        files(&dist, &mut paths)?;
    } else if std::env::var(REQUIRE_ENV).is_ok_and(|v| v == "1") {
        return Err(io::Error::other(format!(
            "{} has no index.html: build the frontend first ({REQUIRE_ENV}=1)",
            dist.display()
        )));
    } else {
        println!(
            "cargo::warning=frontend not built ({}); embedding a notice page",
            dist.display()
        );
        let placeholder = out_dir.join("placeholder");
        std::fs::create_dir_all(&placeholder)?;
        std::fs::write(placeholder.join("index.html"), PLACEHOLDER)?;
        paths.push(placeholder.join("index.html"));
    }
    let root = if built {
        dist.clone()
    } else {
        out_dir.join("placeholder")
    };
    let mut entries = Vec::new();
    for (i, path) in paths.iter().enumerate() {
        let name = path
            .strip_prefix(&root)
            .map_err(io::Error::other)?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        let bytes = std::fs::read(path)?;
        let kind = content_type(path);
        let etag = Sha256::digest(&bytes)
            .iter()
            .take(16)
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let gzip = if compressible(kind) && bytes.len() > 1024 {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
            encoder.write_all(&bytes)?;
            let gz = encoder.finish()?;
            if gz.len() < bytes.len() {
                let gz_path = out_dir.join(format!("{i}.gz"));
                std::fs::write(&gz_path, gz)?;
                format!("Some(include_bytes!({:?}))", gz_path.display().to_string())
            } else {
                "None".to_string()
            }
        } else {
            "None".to_string()
        };
        let source = path.canonicalize()?;
        entries.push((
            name.clone(),
            format!(
                "Asset {{ path: {name:?}, content_type: {kind:?}, bytes: include_bytes!({:?}), gzip: {gzip}, etag: \"\\\"{etag}\\\"\" }}",
                source.display().to_string()
            ),
        ));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut code = String::from("&[\n");
    for (_, entry) in &entries {
        code.push_str("    ");
        code.push_str(entry);
        code.push_str(",\n");
    }
    code.push(']');
    std::fs::write(out_dir.join("assets.rs"), code)?;
    std::fs::write(
        out_dir.join("built.rs"),
        if built { "true" } else { "false" },
    )?;
    Ok(())
}
