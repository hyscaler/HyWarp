# 0004: Portable SQL for PostgreSQL and SQLite

- Status: Accepted, amended by [ADR 0008](0008-mysql-and-mariadb.md)
- Date: 2026-11-15

## Context

Small deployments want SQLite (a file, nothing to run); larger ones want PostgreSQL. Maintaining two query layers doubles the work and the bugs. HyScribe (its ADR 0014) keeps one query set behind a dialect.

## Decision

- One `Db` over sqlx's `Any` driver; the URL scheme picks the engine
- Every query is a `&'static str` written in the SQL both engines accept: `$1` parameters, standard types, `COALESCE` rather than `IFNULL`, no engine-only functions such as `NOW()` or `RANDOM()`
- Types both engines treat alike: `BIGINT` ids and integers, `0`/`1` for booleans, Unix seconds for times, `TEXT` for strings
- Migrations exist twice, `migrations/postgres` and `migrations/sqlite`, with the same numbers and meaning
- Every database test runs on both engines; a guard test fails if a query uses engine-specific syntax

## Consequences

- A query that cannot be written portably needs a new ADR and a dialect switch in `hywarp-db`
- SQLite runs with one connection; it suits small installations, and PostgreSQL is the answer to load
