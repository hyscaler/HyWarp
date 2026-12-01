# 0009: Record keeping: timestamps, authors, soft deletes and history

- Status: Accepted
- Date: 2026-11-27
- Amended by: [ADR 0028](0028-audit-retention.md), 2026-12-01. Audit events are deleted after `AUDIT_RETENTION_DAYS` and lose their client address after `AUDIT_IP_RETENTION_DAYS`

## Context

Projects need to know when records changed and by whom, to undo deletions, and to see how a record looked before. Not every project needs all of it, and each part costs columns, queries and tests. `scripts/init-project.sh` asks for each part.

## Decision

- Every table of records has `created_at` and `updated_at` (Unix seconds), always
- **Authors** (option): `created_by` and `updated_by`, the ID of the signed-in user, or NULL for a sign-up, the setup wizard or the command line. No foreign key: the user may be deleted later
- **Soft deletes** (option): deleting sets `deleted_at` and `deleted_by` and hides the record from every query; admins can list deleted records and restore them. Unique values stay unique among live records through a `deleted_id` column, 0 while live and the row's own ID once deleted, which a unique index includes: MySQL has no partial indexes. A restore fails with `409` if a live record has taken the value since. Deleting a user also ends their sessions
- **History** (option): every create, update, delete and restore stores the record's state after the change, with a version number, the kind of change, when and by whom, in a `<table>_history` table without foreign keys. Secrets (password hashes, TOTP secrets) are never copied; a password change still adds a version saying when and by whom
- Every change takes a `Change { at, by }`. A write, its `updated_at`/`updated_by` stamp and its history version run in one transaction
- API tokens: the owner is the creator (`user_id`); revoking keeps the row with `revoked_at` and `revoked_by`, the token's own form of soft delete; no history (a token never changes)
- Not covered: sessions are deleted for real, since a signed-out session must be gone; audit events are append-only, with `created_at` and `created_by` only

## Consequences

- A new table of records follows the same columns, the live filter on every query when soft deletes are on, and a history table when history is on (AGENTS.md)
- Queries are assembled with `concat!` from fixed pieces, one per option, so a project keeps exactly the SQL it uses; every statement is still a `&'static str`
