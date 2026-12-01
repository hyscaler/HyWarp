// SPDX-License-Identifier: AGPL-3.0-or-later

//! The installation's own pages (docs/adr/0027-public-pages.md): the files
//! of its public folder (`PUBLIC_DIR`, `public` by default), served as
//! they are on the dashboard host, read from disk at each request.
//!
//! A path belongs to the folder when its first segment is the name of one
//! of the folder's top-level entries. The application's own paths come
//! first: an entry named like one of them is never served, and the
//! application's names never reach the folder. Short links come after: a
//! slug that an entry has is refused, and a link made before its entry
//! appeared is hidden by it, which is logged.
//!
//! Only names of letters, digits, `.`, `-` and `_` are read
//! ([`hywarp_links::public_path`]), so no dotfile, `..`, separator, drive,
//! stream or escape reaches the file system. Every step of the path must be
//! a plain folder or a regular file, never a symbolic link or junction, and
//! the file found must lie inside the folder once resolved.

use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::{App, Ready};

/// How long the folder's top-level entries are used before they are read
/// again, in seconds: the longest an entry added or removed takes to count.
pub(crate) const CHECK_SECONDS: i64 = 5;

/// Largest file served, in bytes. A larger one answers `404`, and is
/// logged.
pub(crate) const FILE_MAX: u64 = 8 * 1024 * 1024;

/// How long a browser may keep a file before it asks again, in seconds.
const MAX_AGE: &str = "public, max-age=300";

/// `Cache-Control` of `GET /api/v1/site`: five minutes. Every other API
/// answer is `no-store`.
pub(crate) const SITE_CACHE: &str = "public, max-age=300";

/// The Content Security Policy of every file of the folder: styles and
/// images of this origin, inline styles, and no script, plugin, form,
/// base or frame.
pub(crate) const CSP: &str = "default-src 'self'; script-src 'none'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data:; object-src 'none'; \
     base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// [`CSP`] with `PUBLIC_SCRIPTS=true`: script files of this origin run,
/// inline scripts still do not.
pub(crate) const CSP_SCRIPTS: &str = "default-src 'self'; script-src 'self'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data:; object-src 'none'; \
     base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// The folder's top-level entries, as last read.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Entries {
    /// The folder, resolved; `None` while it is off, missing or not a
    /// folder.
    root: Option<PathBuf>,
    /// The entries served: plain folders and regular files with a public
    /// name that is no path of the application's.
    names: BTreeSet<String>,
    /// The entries with a public name that the application's own paths
    /// hide.
    hidden: BTreeSet<String>,
}

impl Entries {
    /// Whether paths that start with `name` are the folder's.
    fn serves(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    /// Whether an entry has the name `slug`, without regard to case, since
    /// the folder may be on a file system that ignores it: such a slug is
    /// refused (ADR 0027).
    pub(crate) fn takes(&self, slug: &str) -> bool {
        self.names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(slug))
    }
}

/// The entries in memory, with when they were read.
#[derive(Debug)]
pub(crate) struct Cached {
    entries: Arc<Entries>,
    checked_at: i64,
}

impl Cached {
    /// The entries, while they were read less than [`CHECK_SECONDS`]
    /// before `now`.
    fn fresh(&self, now: i64) -> Option<Arc<Entries>> {
        (now - self.checked_at < CHECK_SECONDS).then(|| self.entries.clone())
    }
}

/// Whether the application answers paths that start with `name` itself:
/// a reserved name of its own, or the first segment of an embedded file.
fn application_owns(name: &str) -> bool {
    hywarp_links::is_app_path(name)
        || hywarp_web::ASSETS.iter().any(|asset| {
            asset
                .path
                .split('/')
                .next()
                .is_some_and(|first| first.eq_ignore_ascii_case(name))
        })
}

/// What kind of entry a path is, read without following a link: `None`
/// for a symbolic link, a junction, a device, a pipe or anything that
/// cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Folder,
    File,
}

fn kind(path: &Path) -> Option<Kind> {
    let kind = std::fs::symlink_metadata(path).ok()?.file_type();
    if kind.is_dir() {
        Some(Kind::Folder)
    } else if kind.is_file() {
        Some(Kind::File)
    } else {
        None
    }
}

/// Reads the top-level entries of `dir`; none when it is not there or not
/// a folder.
fn read_entries(dir: &Path) -> Entries {
    let Some((root, listing)) = dir
        .canonicalize()
        .ok()
        .and_then(|root| std::fs::read_dir(&root).ok().map(|listing| (root, listing)))
    else {
        return Entries::default();
    };
    let mut entries = Entries {
        root: Some(root),
        ..Entries::default()
    };
    let names = listing
        .filter_map(Result::ok)
        .filter(|entry| kind(&entry.path()).is_some())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| hywarp_links::is_public_name(name));
    for name in names {
        if application_owns(&name) {
            entries.hidden.insert(name);
        } else {
            entries.names.insert(name);
        }
    }
    entries
}

/// Logs what a fresh read of the folder hides: its entries that the
/// application's paths hide, and the live links its entries hide.
async fn warn_hidden(ready: &Ready, entries: &Entries) {
    if let Some(root) = &entries.root {
        let (folder, count) = (root.display().to_string(), entries.names.len());
        tracing::info!(folder, entries = count, "public folder read");
    }
    for name in &entries.hidden {
        tracing::warn!(
            name,
            "the public folder has an entry named like a path of the application, which is not served"
        );
    }
    for name in &entries.names {
        if matches!(ready.db.link_target(name).await, Ok(Some(_))) {
            tracing::warn!(
                name,
                "the public folder has an entry named like a short link, which it hides"
            );
        }
    }
}

/// The folder's top-level entries, read again when the copy in memory is
/// [`CHECK_SECONDS`] old. A read that finds them changed logs what they
/// hide.
pub(crate) async fn entries(app: &App, ready: &Ready) -> Arc<Entries> {
    let now = app.now();
    let cached = app
        .inner
        .public
        .read()
        .await
        .as_ref()
        .and_then(|cached| cached.fresh(now));
    if let Some(entries) = cached {
        return entries;
    }
    // Two requests may both read the folder; the second finds it unchanged
    // and logs nothing again.
    let mut slot = app.inner.public.write().await;
    let dir = ready.config.pages.public_dir.clone();
    let read = tokio::task::spawn_blocking(move || dir.as_deref().map(read_entries))
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    if slot.as_ref().is_none_or(|cached| *cached.entries != read) {
        warn_hidden(ready, &read).await;
    }
    let entries = Arc::new(read);
    *slot = Some(Cached {
        entries: entries.clone(),
        checked_at: now,
    });
    entries
}

/// Whether `path` lies inside `root`, both resolved: compared by whole
/// components, so `/srv/public2` is not inside `/srv/public`.
pub(crate) fn contained(root: &Path, path: &Path) -> bool {
    path.starts_with(root)
}

/// The file `segments` name in `root`: each step a plain folder, the last
/// a regular file, or a folder's `index.html` (always for a path that ends
/// with `/`, which a file never answers). Resolved, it must still lie in
/// `root`.
fn resolve(root: &Path, segments: &[String], folder: bool) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    let mut last = Kind::Folder;
    for name in segments {
        path.push(name);
        last = kind(&path)?;
    }
    let path = match last {
        Kind::Folder => {
            path.push("index.html");
            (kind(&path)? == Kind::File).then_some(path)?
        }
        Kind::File => (!folder).then_some(path)?,
    };
    path.canonicalize()
        .ok()
        .filter(|real| contained(root, real))
        .map(|_| path)
}

/// What the folder has for a path.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    /// Nothing that may be served.
    Nothing,
    /// A file over [`FILE_MAX`].
    TooLarge(u64),
    /// The file the browser has: its ETag is among those it sent.
    Unchanged(String),
    /// The file: its name, its ETag and its bytes.
    File(String, String, Vec<u8>),
}

/// The ETag of a file of `len` bytes changed at `modified` nanoseconds
/// past the epoch: a new one whenever either changes.
fn etag(len: u64, modified: u128) -> String {
    format!("\"{len:x}-{modified:x}\"")
}

/// Reads what `segments` name in `root`, unless the browser has it:
/// `sent` holds its `If-None-Match`.
fn read(root: &Path, segments: &[String], folder: bool, sent: &str) -> Found {
    let Some(path) = resolve(root, segments, folder) else {
        return Found::Nothing;
    };
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    // Opened, then checked again: what was opened is what is served.
    let Some((file, metadata)) = std::fs::File::open(&path)
        .ok()
        .and_then(|file| file.metadata().ok().map(|metadata| (file, metadata)))
        .filter(|(_, metadata)| metadata.is_file())
    else {
        return Found::Nothing;
    };
    let len = metadata.len();
    if len > FILE_MAX {
        return Found::TooLarge(len);
    }
    let modified = metadata
        .modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    let tag = etag(len, modified);
    if sent.split(',').any(|one| one.trim() == tag) {
        return Found::Unchanged(tag);
    }
    let mut bytes = Vec::new();
    let read = file.take(len).read_to_end(&mut bytes);
    read.map_or(Found::Nothing, |_| Found::File(name, tag, bytes))
}

/// The `Content-Type` of a file by its extension, in any case; `None` for
/// any other, which is sent as a download.
pub(crate) fn content_type(name: &str) -> Option<&'static str> {
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    let known = match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        "pdf" => "application/pdf",
        "woff2" => "font/woff2",
        "json" => "application/json",
        "xml" => "application/xml",
        _ => return None,
    };
    Some(known)
}

/// `404` for a path of the folder that has nothing to serve.
fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        "Not found",
    )
        .into_response()
}

/// A request on the short host (ADR 0014), marked so by
/// [`crate::links::short_host`]: it never gets a file of the folder.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShortHost;

/// What a request asks of the folder: its path and the ETags its browser
/// has (`If-None-Match`).
#[derive(Debug)]
pub(crate) struct Asked {
    path: String,
    sent: String,
}

/// What `req` asks of the folder, if it may ask: a `GET` or `HEAD` on the
/// dashboard host.
pub(crate) fn asked(req: &Request) -> Option<Asked> {
    let read_only = matches!(*req.method(), Method::GET | Method::HEAD);
    let short = req.extensions().get::<ShortHost>().is_some();
    let sent = req
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    (read_only && !short).then(|| Asked {
        path: req.uri().path().to_string(),
        sent: sent.to_string(),
    })
}

/// What the folder answers for what was `asked`, or `None` when the path
/// is not the folder's: nothing asked, setup mode, or a first segment that
/// names no entry.
pub(crate) async fn serve(app: &App, asked: Option<Asked>) -> Option<Response> {
    let Asked { path, sent } = asked?;
    let ready = app.ready_state().await.ok()?;
    let first = path.split('/').nth(1).unwrap_or_default();
    let entries = entries(app, &ready).await;
    let root = entries.root.clone().filter(|_| entries.serves(first))?;
    // From here on the path is the folder's, served or not found.
    let Some((segments, folder)) = hywarp_links::public_path(&path) else {
        return Some(not_found());
    };
    let segments: Vec<String> = segments.into_iter().map(str::to_string).collect();
    let found = tokio::task::spawn_blocking(move || read(&root, &segments, folder, &sent))
        .await
        .unwrap_or(Found::Nothing);
    let csp = if ready.config.pages.scripts {
        CSP_SCRIPTS
    } else {
        CSP
    };
    Some(answer(found, &path, csp))
}

/// The answer for what was found at `path`.
fn answer(found: Found, path: &str, csp: &'static str) -> Response {
    let tagged = |tag: String| {
        [
            (header::CACHE_CONTROL, HeaderValue::from_static(MAX_AGE)),
            (
                header::CONTENT_SECURITY_POLICY,
                HeaderValue::from_static(csp),
            ),
            (
                header::ETAG,
                HeaderValue::try_from(tag).unwrap_or(HeaderValue::from_static("\"\"")),
            ),
        ]
    };
    match found {
        Found::Nothing => not_found(),
        Found::TooLarge(len) => {
            let max = FILE_MAX;
            tracing::warn!(
                path,
                len,
                max,
                "a file of the public folder is too large to serve"
            );
            not_found()
        }
        Found::Unchanged(tag) => (StatusCode::NOT_MODIFIED, tagged(tag)).into_response(),
        Found::File(name, tag, bytes) => {
            let kind = content_type(&name);
            let mut response = (tagged(tag), bytes).into_response();
            let headers = response.headers_mut();
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(kind.unwrap_or("application/octet-stream")),
            );
            if kind.is_none() {
                headers.insert(
                    header::CONTENT_DISPOSITION,
                    HeaderValue::from_static("attachment"),
                );
            }
            response
        }
    }
}

/// `GET /api/v1/site`: what every page may show of the installation,
/// before sign-in and in setup mode too: its public addresses
/// (`PUBLIC_URL`, and the short-link one, which is the same without
/// `SHORT_URL`) and where its privacy policy is (`PRIVACY_URL`), or `null`.
/// Cached for [`300`] seconds; in setup mode nothing is known yet,
/// the answer is `null` throughout and is not cached.
pub(crate) async fn site(State(app): State<App>) -> Response {
    let (body, cache) = match app.ready_state().await.ok() {
        Some(ready) => (
            serde_json::json!({
                "public_url": ready.config.server.public_url.as_str(),
                "short_url": ready.config.server.link_base(),
                "privacy_url": ready.config.pages.privacy_url,
            }),
            SITE_CACHE,
        ),
        None => (
            serde_json::json!({"public_url": null, "short_url": null, "privacy_url": null}),
            "no-store",
        ),
    };
    (
        [(header::CACHE_CONTROL, HeaderValue::from_static(cache))],
        Json(body),
    )
        .into_response()
}

/// Where a page served on any host, the short one too, links to the
/// privacy policy: `PRIVACY_URL`, with a path on this server made absolute
/// on `PUBLIC_URL`.
pub(crate) fn privacy_link(ready: &Ready) -> Option<String> {
    let url = ready.config.pages.privacy_url.as_deref()?;
    Some(if url.starts_with('/') {
        format!("{}{url}", ready.config.server.public_url.as_str())
    } else {
        url.to_string()
    })
}
