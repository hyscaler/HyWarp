// SPDX-License-Identifier: AGPL-3.0-or-later

//! A workspace's links as CSV, out and in (docs/API.md,
//! docs/adr/0018-csv-import-export.md).
//!
//! The export is every member's; the import is for members who create
//! links, checks every row by the rules of creating one link, and creates
//! all of them or none.

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::body::Bytes;
use axum::extract::{FromRequest, Path, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use hywarp_db::{DbError, Imported, NewLink};
use hywarp_links::Blocklist;
use hywarp_links::csv::{self, CsvError, Record};
use serde_json::{Value, json};

use crate::links::{self, Checked, NOT_IN_FUTURE, SLUG_TAKEN, SLUGS_FOR_ADMINS};
use crate::{Actor, ApiError, App};

/// Largest file an import takes, in bytes.
pub(crate) const BODY_MAX: usize = 1024 * 1024;

/// Most links one import creates.
pub(crate) const ROWS_MAX: usize = 5000;

/// Most problems one answer lists.
const PROBLEMS_SHOWN: usize = 100;

/// The columns, in the order the export writes them. An import reads them
/// in any order, without regard to case; `status` and `created_at` are
/// ignored there. `tags` and then `mobile_only` came last, after the
/// others, so files read by position keep their columns, and a file
/// without them still imports.
const COLUMNS: [&str; 9] = [
    "slug",
    "target_url",
    "title",
    "expires_at",
    "disabled",
    "status",
    "created_at",
    "tags",
    "mobile_only",
];

/// `GET /api/v1/workspaces/{id}/links.csv`: the workspace's live links,
/// oldest first, with their tags one name per line of their cell, for
/// every member. Cells that a spreadsheet would run as a formula start
/// with `'`.
pub(crate) async fn export(
    State(app): State<App>,
    authed: Actor,
    Path(workspace_id): Path<i64>,
) -> Result<Response, ApiError> {
    links::role_in(&authed, workspace_id).await?;
    let found = authed.ready.db.workspace_links(workspace_id).await?;
    let ids: Vec<i64> = found.iter().map(|link| link.id).collect();
    let tags = authed.ready.db.tag_names_of(workspace_id, &ids).await?;
    let blocklist = crate::abuse::blocklist(&app, &authed.ready).await?;
    // A byte order mark, so spreadsheets read the file as UTF-8.
    let mut out = String::from("\u{feff}");
    csv::write_record(&mut out, &COLUMNS);
    for link in &found {
        let expires_at = link
            .expires_at
            .map(hywarp_links::utc_label)
            .unwrap_or_default();
        let disabled = yes_or_no(link.disabled_at.is_some());
        let status = hywarp_links::link_status(
            link.taken_down_at,
            blocklist.blocks(&link.target_url),
            link.expires_at,
            link.disabled_at,
            authed.now,
        );
        let created_at = hywarp_links::utc_label(link.created_at);
        let tags = csv::tags_cell(tags.get(&link.id).map_or(&[][..], Vec::as_slice));
        csv::write_record(
            &mut out,
            &[
                &link.slug,
                &link.target_url,
                &link.title,
                &expires_at,
                disabled,
                status.as_str(),
                &created_at,
                &tags,
                yes_or_no(link.mobile_only.0),
            ],
        );
    }
    // Computed outside the macro, which skips its fields when nothing logs.
    let count = found.len();
    let by = authed.id();
    tracing::info!(by, workspace_id, count, "links exported");
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/csv; charset=utf-8"),
            ),
            (
                header::CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment; filename=\"links.csv\""),
            ),
        ],
        out,
    )
        .into_response())
}

/// A yes or no cell, as [`flag`] reads it back.
fn yes_or_no(yes: bool) -> &'static str {
    if yes { "true" } else { "false" }
}

/// The raw body of an upload; its problems, a body over its route's
/// limit above all, answer as problem+json.
pub(crate) struct Upload(pub(crate) Bytes);

impl<S: Send + Sync> FromRequest<S> for Upload {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Upload, ApiError> {
        Bytes::from_request(req, state)
            .await
            .map(Upload)
            .map_err(|rejection| ApiError::new(rejection.status(), rejection.body_text()))
    }
}

/// Something wrong in the file: its row, the column when one is to blame,
/// and a message of ours, never the file's own text.
struct Problem {
    row: usize,
    column: Option<&'static str>,
    message: String,
}

impl Problem {
    fn new(row: usize, column: Option<&'static str>, message: impl Into<String>) -> Problem {
        Problem {
            row,
            column,
            message: message.into(),
        }
    }
}

/// `422` with `detail` and the first [`PROBLEMS_SHOWN`] problems in
/// `rows`.
fn rejected(detail: &str, problems: &[Problem]) -> Response {
    let rows: Vec<Value> = problems
        .iter()
        .take(PROBLEMS_SHOWN)
        .map(|problem| {
            json!({
                "row": problem.row,
                "column": problem.column,
                "message": problem.message,
            })
        })
        .collect();
    let body = json!({
        "type": "about:blank",
        "title": "Unprocessable Entity",
        "status": 422,
        "detail": detail,
        "rows": rows,
    });
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        )],
        body.to_string(),
    )
        .into_response()
}

/// `422` for rows that did not pass: nothing was imported.
fn refused(problems: &[Problem]) -> Response {
    let detail = format!("Nothing was imported. Problems found: {}.", problems.len());
    rejected(&detail, problems)
}

/// Which field each known column is in, from the header row; what is wrong
/// with the header goes to `problems`.
fn read_header(header: &Record, problems: &mut Vec<Problem>) -> HashMap<&'static str, usize> {
    let mut found = HashMap::new();
    for (index, name) in header.fields.iter().enumerate() {
        let name = name.trim().to_ascii_lowercase();
        match COLUMNS.iter().find(|column| **column == name) {
            Some(column) => {
                if found.insert(*column, index).is_some() {
                    problems.push(Problem::new(
                        header.row,
                        Some(*column),
                        "This column appears twice. Keep one.",
                    ));
                }
            }
            None => problems.push(Problem::new(
                header.row,
                None,
                format!(
                    "Column {} is not one of {}. Rename or remove it.",
                    index + 1,
                    COLUMNS.join(", ")
                ),
            )),
        }
    }
    if !found.contains_key("target_url") {
        problems.push(Problem::new(
            header.row,
            Some("target_url"),
            "This column is required.",
        ));
    }
    found
}

/// A `disabled` or `mobile_only` cell: empty, `false`, `no` or `0` for
/// no, `true`, `yes` or `1` for yes, in any case.
fn flag(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "" | "false" | "no" | "0" => Some(false),
        "true" | "yes" | "1" => Some(true),
        _ => None,
    }
}

/// A row that passed every check.
struct Row {
    row: usize,
    slug: Option<String>,
    target_url: String,
    title: String,
    expires_at: Option<i64>,
    disabled: bool,
    /// `None` for an empty cell, or a file without the column.
    mobile_only: Option<bool>,
    tags: Vec<String>,
}

/// Checks one data row by the rules of creating a link; its problems go
/// to `problems`.
fn check_row(
    authed: &Actor,
    blocklist: &Blocklist,
    columns: &HashMap<&'static str, usize>,
    width: usize,
    record: &Record,
    problems: &mut Vec<Problem>,
) -> Option<Row> {
    let row = record.row;
    if record.fields.len() != width {
        problems.push(Problem::new(
            row,
            None,
            format!(
                "This row has {} fields but the header has {width}.",
                record.fields.len()
            ),
        ));
        return None;
    }
    let cell = |name: &str| {
        columns
            .get(name)
            .and_then(|index| record.fields.get(*index))
            .map(String::as_str)
    };
    let before = problems.len();
    // A blocked target answers the blocked message on `target_url`, as creating
    // one link does (docs/adr/0016-abuse-controls.md).
    let checked = links::check(
        &authed.ready,
        blocklist,
        cell("slug"),
        Some(cell("target_url").unwrap_or_default()),
        cell("title"),
    );
    let checked = checked
        .map_err(|err| {
            for (column, message) in err.errors.unwrap_or_default() {
                problems.push(Problem::new(row, Some(column), message));
            }
        })
        .ok();
    let expires_at = match cell("expires_at").map(str::trim).unwrap_or_default() {
        "" => None,
        text => match hywarp_links::parse_utc(text) {
            Some(at) if at > authed.now => Some(at),
            Some(_) => {
                problems.push(Problem::new(row, Some("expires_at"), NOT_IN_FUTURE));
                None
            }
            None => {
                problems.push(Problem::new(
                    row,
                    Some("expires_at"),
                    "Use a UTC date and time such as 2030-12-31T23:59:59Z.",
                ));
                None
            }
        },
    };
    let mut yes = |column: &'static str| {
        flag(cell(column).unwrap_or_default()).unwrap_or_else(|| {
            problems.push(Problem::new(row, Some(column), "Use true or false."));
            false
        })
    };
    let disabled = yes("disabled");
    let mobile_only = cell("mobile_only")
        .filter(|text| !text.trim().is_empty())
        .map(|_| yes("mobile_only"));
    let names = csv::cell_tags(cell("tags").unwrap_or_default());
    let tags = hywarp_links::check_tags(&names).unwrap_or_else(|message| {
        problems.push(Problem::new(row, Some("tags"), message));
        Vec::new()
    });
    let Checked {
        slug,
        target_url,
        title,
    } = checked.filter(|_| problems.len() == before)?;
    Some(Row {
        row,
        slug,
        target_url: target_url.unwrap_or_default(),
        title: title.unwrap_or_default(),
        expires_at,
        disabled,
        mobile_only,
        tags,
    })
}

/// A generated slug that no other link of the import has, and no entry of
/// the public folder (docs/adr/0027-public-pages.md).
fn fresh(
    app: &App,
    public: &crate::public::Entries,
    used: &mut HashSet<String>,
) -> Result<String, ApiError> {
    for _ in 0..links::ATTEMPTS {
        let slug = hywarp_links::generate_slug(&app.random()?);
        if !public.takes(&slug) && used.insert(slug.clone()) {
            return Ok(slug);
        }
    }
    Err(ApiError::internal("no free generated slug"))
}

/// `POST /api/v1/workspaces/{id}/links.csv`: creates a link for every row
/// of a CSV file, or none. Not for viewers.
pub(crate) async fn import(
    State(app): State<App>,
    authed: Actor,
    Path(workspace_id): Path<i64>,
    Upload(body): Upload,
) -> Result<Response, ApiError> {
    let role = links::role_in(&authed, workspace_id).await?;
    if !role.can_create() {
        return Err(ApiError::forbidden("Viewers cannot import links."));
    }
    let Ok(text) = std::str::from_utf8(&body) else {
        return Ok(rejected("The file must be UTF-8 text.", &[]));
    };
    let records = match csv::parse(text, ROWS_MAX + 1) {
        Ok(records) => records,
        Err(CsvError::TooManyRecords) => {
            let detail = format!("A file may hold at most {ROWS_MAX} links.");
            return Ok(rejected(&detail, &[]));
        }
        Err(CsvError::Malformed { row, message }) => {
            let problem = Problem::new(row, None, message);
            return Ok(rejected("The file is not valid CSV.", &[problem]));
        }
    };
    let mut records = records.iter();
    let Some(header) = records.next() else {
        return Ok(rejected(
            "The file is empty. Its first row names the columns, such as slug,target_url,title.",
            &[],
        ));
    };
    let mut problems = Vec::new();
    let columns = read_header(header, &mut problems);
    // Rows read by a wrong header would only repeat its problems.
    if !problems.is_empty() {
        return Ok(refused(&problems));
    }
    let blocklist = crate::abuse::blocklist(&app, &authed.ready).await?;
    let public = crate::public::entries(&app, &authed.ready).await;
    let defaults = links::defaults_of(&authed, workspace_id).await?;
    let choose_slugs = links::may_choose_slug(role, &defaults).is_ok();
    let mut rows = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for record in records {
        let Some(row) = check_row(
            &authed,
            &blocklist,
            &columns,
            header.fields.len(),
            record,
            &mut problems,
        ) else {
            continue;
        };
        if row.slug.is_some() && !choose_slugs {
            problems.push(Problem::new(row.row, Some("slug"), SLUGS_FOR_ADMINS));
        }
        if let Some(slug) = &row.slug {
            if public.takes(slug) {
                problems.push(Problem::new(
                    row.row,
                    Some("slug"),
                    hywarp_links::SLUG_RESERVED,
                ));
            }
            match seen.get(slug) {
                Some(first) => problems.push(Problem::new(
                    row.row,
                    Some("slug"),
                    format!("This slug is already on row {first}. Choose another."),
                )),
                None => {
                    seen.insert(slug.clone(), row.row);
                }
            }
        }
        rows.push(row);
    }
    if !problems.is_empty() {
        return Ok(refused(&problems));
    }
    if rows.is_empty() {
        return Ok(rejected("The file has no links.", &[]));
    }

    let key = format!("link:{}", authed.id());
    {
        let max = authed.ready.config.link_create_per_hour;
        let mut limiter = app.inner.link_limiter.lock().await;
        // Room for every row: what was made within the hour, and the rows,
        // within the limit.
        limiter
            .check(
                &key,
                max.saturating_add(1).saturating_sub(rows.len()),
                authed.now,
            )
            .map_err(ApiError::too_many)?;
        for _ in &rows {
            limiter.fail(&key, authed.now);
        }
    }

    // An empty cell takes the organization's default, as a field left out
    // of a create does (docs/adr/0025-link-defaults.md).
    let default_expiry = defaults.expiry_days.map(|days| authed.now + days * 86_400);
    let mut used: HashSet<String> = rows.iter().filter_map(|row| row.slug.clone()).collect();
    let mut slugs = Vec::with_capacity(rows.len());
    for row in &rows {
        let slug = match &row.slug {
            Some(slug) => slug.clone(),
            None => fresh(&app, &public, &mut used)?,
        };
        slugs.push(slug);
    }
    for _ in 0..links::ATTEMPTS {
        let news: Vec<NewLink> = rows
            .iter()
            .zip(&slugs)
            .map(|(row, slug)| NewLink {
                workspace_id,
                slug,
                target_url: &row.target_url,
                title: &row.title,
                expires_at: row.expires_at.or(default_expiry),
                disabled_at: row.disabled.then_some(authed.now),
                mobile_only: row.mobile_only.unwrap_or(defaults.mobile_only),
                tags: &row.tags,
                change: authed.change(),
            })
            .collect();
        let imported = authed.ready.db.import_links(&news).await;
        drop(news);
        match imported {
            Ok(Imported::Created { links, tags }) => {
                let answer = imported_answer(&authed, workspace_id, links.len()).await;
                // As creating one link does, after the event of the links.
                for id in tags {
                    crate::tags::record(&authed, "tag.created", id).await;
                }
                return Ok(answer);
            }
            Ok(Imported::Taken(taken)) => {
                let taken: HashSet<usize> = taken.into_iter().collect();
                let mut problems = Vec::new();
                let pairs = rows.iter().zip(slugs.iter_mut()).enumerate();
                for (_, (row, slot)) in pairs.filter(|(index, _)| taken.contains(index)) {
                    if row.slug.is_some() {
                        problems.push(Problem::new(row.row, Some("slug"), SLUG_TAKEN));
                    } else {
                        // A generated slug someone has: another one.
                        *slot = fresh(&app, &public, &mut used)?;
                    }
                }
                if !problems.is_empty() {
                    return Ok(refused(&problems));
                }
            }
            // A slug was taken while the links were written: look again.
            Err(DbError::Conflict) => {}
            Err(err) => return Err(err.into()),
        }
    }
    Err(ApiError::conflict(
        "Other links took some of the slugs while importing. Try again.",
    ))
}

/// The answer to an import that created `count` links, recorded as one
/// audit event.
async fn imported_answer(authed: &Actor, workspace_id: i64, count: usize) -> Response {
    let target = format!("workspace:{workspace_id}:links:{count}");
    let detail = format!("{count} links");
    let scope = crate::audit::Scope {
        workspace_id,
        detail: Some(&detail),
    };
    crate::audit::record_in(authed, scope, "link.imported", &target).await;
    let by = authed.id();
    tracing::info!(by, workspace_id, count, "links imported");
    (StatusCode::CREATED, Json(json!({ "created": count }))).into_response()
}
