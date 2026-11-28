# 0018: CSV import and export of links

- Status: Accepted
- Date: 2026-11-28

## Context

People move links in bulk: out of another shortener, between workspaces, into a spreadsheet to review or back up. One link at a time through the dialog or the API does not scale to hundreds of links, and a script per user is a lot to ask. CSV is what every spreadsheet and shortener reads and writes. A CSV file is untrusted input, and a CSV file opened in a spreadsheet is a known attack vector (formula injection), so both directions need care.

## Decision

- **One route, two methods.** `GET /api/v1/workspaces/{id}/links.csv` exports, `POST` to the same path imports. The path sits next to the workspace's links and follows their authorization: the export is every member's (viewers too, as the list is), the import needs a role that creates links (Members and up); non-members get `404`
- **Columns.** `slug`, `target_url`, `title`, `expires_at`, `disabled`, `status`, `created_at`, in that order on export. `status` is `active`, `expired`, `disabled`, `blocked` or `taken_down` ([ADR 0016](0016-abuse-controls.md)), so a link a site admin took down or whose host is blocked is exported with that said rather than silently looking live. `expires_at` and `created_at` are ISO 8601 in UTC (`2030-12-31T23:59:59Z`), `expires_at` empty for none; `disabled` is `true` or `false`. No clicks, no tags, no IDs: the file describes links, not their statistics, and an ID means nothing in another workspace
- **Import reads by header.** A header row is required and names known columns in any order, without regard to case or surrounding spaces. `target_url` is required, the rest optional; `status` and `created_at` are accepted and ignored, so an export reads back as it is (a taken-down link imported again starts without a takedown, but its target is checked against the blocklist like any other). An unknown or repeated column refuses the file, so a typo does not quietly drop a column. `expires_at` takes a date (`2030-12-31`, its midnight in UTC) or a date and time, with an optional `Z` or `+00:00`; other offsets are refused rather than guessed at
- **Same rules as one link.** Every row goes through the create path's checks (`check` in `crates/hywarp-http/src/links.rs`: slug, target with the own-host rule, the blocked hosts of ADR 0016 with `is blocked` on `target_url`, title), the expiry must be in the future, and slugs must be unique among live links and within the file. Rows without a slug get generated ones, never repeated within the file
- **All or nothing.** The links are written in one transaction, each with its `created` history version, after a check that none of the slugs is live; any problem means nothing is created. A slug taken by someone else between the check and the write rolls the transaction back and the import looks again (three tries, then `409`). A generated slug that turns out to be taken is replaced
- **Per-row errors.** A refused file answers `422` problem+json with `rows: [{row, column, message}]`: the row as a spreadsheet numbers it (1 is the header), the column to blame or `null`, and a message of ours, never the file's text echoed back. At most 100 are listed; `detail` counts them all
- **Limits.** The body is capped at 1 MiB on this route only (`DefaultBodyLimit` on the route; the rest of the API keeps 64 KiB), at most 5000 links per file, and every row counts against `LINK_CREATE_PER_HOUR`: a file that does not fit in what is left of the hour is refused whole with `429`, checked after the rows pass so a broken file does not spend the budget
- **One audit event.** `link.imported` with target `workspace:{id}:links:{count}`, rather than one `link.created` per row, so a 5000-row import does not bury the log; every link still has its own history
- **Our own parser.** RFC 4180 in `crates/hywarp-links/src/csv.rs`, about a hundred lines with no dependency: quoted fields, doubled quotes, CRLF, LF or a lone CR, UTF-8 only, an optional byte order mark, blank lines skipped but counted. The well-known crates would each be a new dependency for cargo vet and deny to cover, for less code than their configuration. Malformed text (an unclosed quote, a quote inside an unquoted field, text after a closing quote) refuses the file with its row. The `csv` fuzz target checks that any text either fails or writes back to the same records, that anything the exporter writes reads back exactly, and that a time that is read writes back as the same time
- **Formula injection.** On export, a cell starting with `=`, `+`, `-`, `@`, a tab or a carriage return gets a `'` in front, the OWASP advice, so a spreadsheet shows it as text instead of running it. A cell starting with `'` gets one more, so the import can take exactly one `'` off a cell whose next character is one of those or `'`, and an export reads back unchanged. The export starts with a byte order mark so spreadsheets read it as UTF-8, and is `text/csv` with `Content-Disposition: attachment` and the API's `no-store`

## Consequences

- An export of one workspace imports into another only after its slugs are deleted or changed, since slugs are one address space; the per-row errors say which
- A slug like `-launch` exports as `'-launch` and reads back as `-launch`; a spreadsheet shows the `'` only while editing
- The import is one transaction of up to 5000 rows; on SQLite it holds the write lock while it runs, so other link writes wait for it
- Tags (a parallel track) are not in the file; adding a column later is compatible, since import reads by header
