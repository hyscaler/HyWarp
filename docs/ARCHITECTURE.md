# Architecture

## Crates

The workspace is a stack: each crate depends only on the ones below it.

| Crate | Depends on | Job |
| --- | --- | --- |
| `hywarp` | all | `main.rs` gathers arguments, environment, folder and terminal; `lib.rs` runs the commands, so every command is testable in process |
| `hywarp-http` | setup, db, links, auth, config, web | Router, extractors, handlers, middleware |
| `hywarp-setup` | db, auth, config | The wizard's checks and `install`, shared by the browser and terminal wizards |
| `hywarp-db` | config | `Db`: every query and both migration sets |
| `hywarp-auth` | | Argon2id, tokens, TOTP; no I/O |
| `hywarp-links` | | Short link rules: slugs, reserved names, target URLs, generated slugs, organization slugs, blocked host patterns, telling a phone or tablet from other visitors, UTC times and the CSV reader and writer of link imports and exports; no I/O |
| `hywarp-config` | | `.env` loading, validation and atomic writing |
| `hywarp-service` | | Lock, pid and stop files, signals, spawning, log rotation and tailing |
| `hywarp-web` | | `build.rs` embeds `frontend/dist`, gzipped, with ETags |

A new feature usually adds queries to `hywarp-db` (or a new `<app>-<feature>` crate on top of it), a module of handlers in `hywarp-http`, a section in `docs/API.md`, and pages under `frontend/src/features/`.

## Start up

`hywarp start` (also the default command):

1. Refuses root (Unix), loads `.env` with the real environment on top, and reads the GeoIP database into memory when `GEOIP_DATABASE` names one. With detailed analytics on and no such file, a background task loads the DB-IP database in `data/geoip/` and downloads a new month's when one is out, or MaxMind's GeoLite2 City when `MAXMIND_ACCOUNT_ID` and `MAXMIND_LICENSE_KEY` are set (ADR 0022); the start never waits for it
2. Takes the exclusive lock `run/hywarp.lock`; a second server fails here. Holding the lock is what "running" means, so a crash can never leave a stale "running" state behind
3. With a configuration: connects, runs migrations, on SQLite locks `<file>.lock` (ADR 0024), and serves the application. Without one: setup mode (below)
4. Binds `BIND_HOST:PORT`, installs its signal handlers, logs `listening` and only then writes `run/hywarp.pid`, starts the hourly sweep of expired sessions, ended single sign-ons, old rate limit attempts, click rows past their retention and the addresses and user agents in them past theirs, the secrets of past days' visitor keys (ADR 0022), and audit events and their addresses past theirs (ADR 0028), and serves until SIGTERM, SIGINT (Ctrl+C on Windows) or a stop request (`run/hywarp.stop`), then finishes requests in flight

`hywarp service start` runs the same binary with `start` in the background, detached, with its output appended to `logs/hywarp.log` (rotated at 10 MiB, five kept), and waits until it has written its pid, so a server that cannot bind is reported as failed. While a server has the lock but no pid yet it is starting, and `service stop` refuses to signal it. `service stop` sends SIGTERM (Unix) or writes the stop file (Windows), and kills the server after 15 seconds.

The process umask is 077, so everything it creates (the database, logs, `.env`) is readable by its user only.

## Setup mode

Without `DATABASE_URL` the server starts in setup mode: only `/api/v1/setup/*`, the health checks and the frontend answer; every other API route answers `503`. It prints a one-time access secret (or uses the one `service start` passed in `HYWARP_SETUP_SECRET`). docs/SETUP_WIZARD.md has the flow.

Install migrates the chosen database, creates the admin, writes `.env` last and loads it back. The running server then switches to the application in place, on the same listener, with no restart. A changed port or bind address takes effect at the next start.

## A request

```
TCP -> access_log -> security_headers -> body limit (64 KiB) -> short host check -> router
        /healthz, /readyz
        /api/v1/...      -> extractors -> handler -> Db
        GET /{entry}/... -> a file of the public folder, on the dashboard host, unless the
                            frontend has a file or route of that name (ADR 0027)
        GET /{slug}      -> 302 to a live link's target (410 when taken down or its host is blocked;
                            the QR code of a mobile-only link for anything but a phone or tablet;
                            with detailed analytics on, a browser outside Europe gets a brief page
                            first, ADR 0022)
        anything else    -> embedded frontend (index.html for app routes)
```

- **The short host check** applies only with `SHORT_URL` set ([ADR 0014](adr/0014-short-link-domain.md)): on that host every request but `/healthz` and a slug redirect is `404`, so no frontend, API or cookie is ever served there. Other hosts pass untouched
- **Extractors** do the checks, so a handler cannot forget one: `Authed` (session cookie, sliding expiry, CSRF on unsafe methods, a disabled user is signed out), `Admin` (role), `ClientIp` (`X-Forwarded-For` only with `BEHIND_PROXY=true`), `Body<T>` (JSON whose errors become problem documents)
- **Errors** are RFC 7807 `application/problem+json`; field errors carry `errors: {field: message}`. Internal errors are logged with detail and answered with a generic `500`
- **State**: `App` holds the mode (setup or ready) behind a lock, the rate limits kept in memory (the setup secret, link creation, screen reports), the blocked hosts' copy, and the `Runtime`: the clock and randomness, injected so tests control time and can make randomness fail, and point the optional CAPTCHA check (ADR 0020) at a provider of their own

## Database

`sqlx` with its `Any` driver, so one `Db` serves every supported engine. Every statement is a `&'static str` with `$1` style parameters; no SQL is ever built from input (ADR 0004). Booleans are stored as `0`/`1` integers and times as Unix seconds, which every engine treats the same.

Migrations live in `crates/hywarp-db/migrations/<engine>`, one folder per engine with the same numbers in each, applied at start and by `hywarp migrate`.

Session tokens are stored as their SHA-256; a leaked database does not leak sessions.

## Several servers

On PostgreSQL several servers can serve one installation ([ADR 0024](adr/0024-several-instances.md)). Whatever one server must see of another's work is in the database: sessions, single sign-ons under way, the rate limits on guesses and mail, and the version of the blocked hosts, which each server checks every 5 seconds. Migrations run under sqlx's advisory lock, and the first admin under one of HyWarp's own. Metrics, the click queue, the in-memory limits and the setup wizard stay per server. A server on SQLite locks `<file>.lock` so no second server shares the file.

## Frontend

`frontend/` is a Vite single-page app built from shadcn-admin. `npm run build` writes `frontend/dist`, which `hywarp-web`'s build script embeds into the binary (gzipped copies of text files over 1 KiB, a strong ETag per file, `immutable` caching for hashed assets). Without a build, a notice page is embedded so `cargo build` works without Node; release builds set `HYWARP_REQUIRE_FRONTEND=1` to refuse that.

API calls go through `frontend/src/api/client.ts`, which keeps the CSRF token in memory and turns problem documents into errors. `docs/API.md` is the contract between the two halves.
