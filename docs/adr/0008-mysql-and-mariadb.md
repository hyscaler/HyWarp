# 0008: MySQL and MariaDB, and engines chosen per project

- Status: Accepted
- Date: 2026-11-27

## Context

Some deployments run MySQL or MariaDB rather than PostgreSQL, and some projects want all three. MySQL differs where ADR 0004's portable SQL leaned on PostgreSQL and SQLite: it takes `?` parameters, not `$1`; it has no `RETURNING` (MariaDB has it only for some statements); and it counts only changed rows as affected.

## Decision

- The template supports SQLite, PostgreSQL, MySQL and MariaDB together, and tests all four. A project keeps SQLite and any of the servers: `scripts/init-project.sh` asks, and strips the engines it does not keep
- Statements stay written once with `$1` parameters, each used once and in order (the portability test checks). For MySQL and MariaDB each statement is rewritten to `?` once and kept, so the text is still a `&'static str` made only from the program's own statements, never from input
- No `RETURNING`: a write is followed by a read by its unique key. No `ON CONFLICT`. Nothing reads affected-row counts of updates that may change nothing
- MySQL tables use InnoDB (foreign keys) and `utf8mb4_bin`, so text compares exactly as in the other engines; indexed text has a length
- SQLite stays in every project: it is the test engine for faults (triggers make chosen statements fail), and small installs need no server

## Consequences

- A query that cannot be written this way needs a new ADR and a dialect switch in `hywarp-db`
- MySQL connections use TLS when the server offers it (sqlx's default, `ssl-mode=PREFERRED`); set `ssl-mode=REQUIRED` in `DATABASE_URL` when the database is on another host
- Test runs that touch the servers need `scripts/test-db.sh up` (Docker); CI starts the same servers
