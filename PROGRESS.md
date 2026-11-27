# Progress

Last updated: 2026-11-28

## Current phase

**Short links work end to end.** Personal workspaces, links (create, list and search, edit, soft delete, restore, history), the `/{slug}` redirect and the dashboard's Links page are built and pass every gate: 100% Rust coverage on SQLite and PostgreSQL, no surviving mutants, the new `links` fuzz target, and 100% on the frontend's api, lib and hooks. A smoke run of the real binary (setup, sign-in, create, redirect) passed. Link creation is rate limited per user (`LINK_CREATE_PER_HOUR`, default 120), and an optional separate short-link domain (`SHORT_URL`, [ADR 0014](docs/adr/0014-short-link-domain.md)) serves redirects and `/healthz` only. Click statistics ([ADR 0013](docs/adr/0013-click-statistics.md)) count each redirect per link, UTC day, referrer host and bot flag, with a per-link chart and a click column in the dashboard. Organizations are next.

## Open setup steps

- Set a real security contact in `SECURITY.md` (still `security@example.com`)
- Push `development` to `origin` (https://github.com/hyscaler/HyWarp) and check that GitHub Actions run on a first `test-*` tag; the workflow is new and has not run yet
- Choose the short-link domain and the project domain
- Try the Links page in a browser: the smoke run covered the API and the redirect, not the page itself

## Next actions

1. Organizations ([ADR 0011](docs/adr/0011-organizations.md)): creating one at sign-up or later, invitations by email, members and roles, leaving and removal (soft, with history)
2. Bound the background click recording (a fixed-size queue instead of one task per redirect), so a redirect flood cannot pile up tasks waiting for database connections
3. Upstream to the template: `TMPDIR` in `scripts/ram-target.sh`, test database data in tmpfs in `scripts/test-db.sh`, and the `restore_user` versioning fix
