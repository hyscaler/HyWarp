# Progress

Last updated: 2026-11-28

## Current phase

**Short links work end to end.** Personal workspaces, links (create, list and search, edit, soft delete, restore, history), the `/{slug}` redirect and the dashboard's Links page are built and pass every gate: 100% Rust coverage on SQLite and PostgreSQL, no surviving mutants, the new `links` fuzz target, and 100% on the frontend's api, lib and hooks. A smoke run of the real binary (setup, sign-in, create, redirect) passed. Link creation is rate limited per user (`LINK_CREATE_PER_HOUR`, default 120), and an optional separate short-link domain (`SHORT_URL`, [ADR 0014](docs/adr/0014-short-link-domain.md)) serves redirects and `/healthz` only. Click statistics ([ADR 0013](docs/adr/0013-click-statistics.md)) count each redirect per link, UTC day, referrer host and bot flag, with a per-link chart and a click column in the dashboard; clicks are recorded by one background worker behind a bounded queue, so a redirect flood cannot pile up tasks. Organizations are built ([ADR 0011](docs/adr/0011-organizations.md), [ADR 0012](docs/adr/0012-organization-details.md)): creation from the dashboard or at sign-up, rename, soft delete and restore, members and roles, leaving, and invitations by email, with every role tested against every action on both engines. Concurrent Owner demotions and removals are serialized per organization, so the last Owner stays on PostgreSQL too. Abuse controls ([ADR 0016](docs/adr/0016-abuse-controls.md)) let site admins block target hosts (in memory for the redirect) and take down links by slug; both answer `410` and have admin pages, with the `blocklist` fuzz target.

## Open setup steps

- Set a real security contact in `SECURITY.md` (still `security@example.com`)
- Push `development` to `origin` (https://github.com/hyscaler/HyWarp) and check that GitHub Actions run on a first `test-*` tag; the workflow is new and has not run yet
- Choose the short-link domain and the project domain
- Try the Links page in a browser: the smoke run covered the API and the redirect, not the page itself
- Try the organization pages and the invitation flow in a browser, with real SMTP: tests covered the API and the frontend's api, lib and hooks, not the pages
- Try the Blocked hosts and Takedowns pages in a browser: tests covered the API and the frontend's api, lib and hooks, not the pages
- Decide how a site admin repairs an organization whose only Owner's account was deleted (ADR 0012)

## Next actions

1. Upstream to the template: `TMPDIR` in `scripts/ram-target.sh`, test database data in tmpfs and 1 GB shared memory in `scripts/test-db.sh`, the `restore_user` versioning fix, and the database URL masking fix with the exact `config_values` fuzz check
