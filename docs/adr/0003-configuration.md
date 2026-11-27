# 0003: Configuration in .env, written by a wizard

- Status: Accepted
- Date: 2026-11-15

## Context

Operators should not have to edit a configuration file to get started, but configuration must stay a plain file they can read, back up and change.

## Decision

- One `.env` in the installation folder, mode 0600, refused if other users can read it. Real environment variables override it (containers, CI)
- Without `DATABASE_URL` the server starts in setup mode: a browser wizard guarded by a one-time secret printed on the server, or `hywarp setup` in the terminal. Both share `hywarp-setup`'s checks
- Install writes `.env` last, atomically, after the database is migrated and the admin exists, so a failure leaves nothing half done; the running server then switches to the application in place
- Safe defaults: listen on `127.0.0.1`, JSON logs, a week of session lifetime
- `hywarp config check` validates without starting

## Consequences

- A fresh installation is never open to whoever reaches it first
- Changing settings means editing `.env` and restarting
