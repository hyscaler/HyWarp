# Progress

Last updated: 2026-11-28

## Current phase

**Short links work end to end.** Personal workspaces, links (create, list and search, edit, soft delete, restore, history), the `/{slug}` redirect and the dashboard's Links page are built and pass every gate: 100% Rust coverage on SQLite and PostgreSQL, no surviving mutants, the new `links` fuzz target, and 100% on the frontend's api, lib and hooks. A smoke run of the real binary (setup, sign-in, create, redirect) passed. Link creation is rate limited per user (`LINK_CREATE_PER_HOUR`, default 120), and an optional separate short-link domain (`SHORT_URL`, [ADR 0014](docs/adr/0014-short-link-domain.md)) serves redirects and `/healthz` only. Click statistics ([ADR 0013](docs/adr/0013-click-statistics.md)) count each redirect per link, UTC day, referrer host and bot flag, with a per-link chart and a click column in the dashboard; clicks are recorded by one background worker behind a bounded queue, so a redirect flood cannot pile up tasks. Organizations are built ([ADR 0011](docs/adr/0011-organizations.md), [ADR 0012](docs/adr/0012-organization-details.md)): creation from the dashboard or at sign-up, rename, soft delete and restore, members and roles, leaving, and invitations by email, with every role tested against every action on both engines. Concurrent Owner demotions and removals are serialized per organization, so the last Owner stays on PostgreSQL too. Links can expire or be disabled ([ADR 0015](docs/adr/0015-link-expiry.md)): they answer `410 Gone`, count no click and keep their slug, and the Links page shows a status badge with an expiry picker and a Disabled switch in the dialog. Every link has a QR code (`/api/v1/links/{id}/qr.svg`, drawn server-side) with a preview and SVG and PNG downloads on the Links page. Deleting an organization's only Owner hands it to the longest-standing Admin or Member, deletes it when nobody is left, and leaves one with Viewers only for a site admin to repair from the Users page. `/{slug}+` shows a preview page of where a link goes (destination, title, workspace, a Continue link) on both hosts without counting a click, and the Links page can copy the preview URL. Abuse controls ([ADR 0016](docs/adr/0016-abuse-controls.md)) let site admins block target hosts (held in memory for the redirect) and take down links by slug; both answer `410` like expired links, previews included, with admin pages and the `blocklist` fuzz target. Links can carry tags ([ADR 0017](docs/adr/0017-tags.md)): per workspace, unique without regard to case, created by members (also by naming them on a link), renamed, deleted and restored by admins and owners, filtered with `?tag=`, and kept in link history; the Links page has tag chips, a tag filter, a tag input in the link dialog and a Tags dialog. The findings of the review of abuse controls and tags are fixed (HISTORY.md, 2026-11-28).

## Open setup steps

- Set a real security contact in `SECURITY.md` (still `security@example.com`)
- Push `development` to `origin` (https://github.com/hyscaler/HyWarp) and check that GitHub Actions run on a first `test-*` tag; the workflow is new and has not run yet
- Choose the short-link domain and the project domain
- Try the Links page in a browser: the smoke run covered the API and the redirect, not the page itself
- Try the expiry picker and the Disabled switch on the Links page in a browser (tests covered the API, the redirect and the frontend's api, lib and hooks)
- Try the tag chips, the tag filter, the tag input and the Tags dialog on the Links page in a browser (tests covered the API and the frontend's api, lib and hooks)
- Try the organization pages and the invitation flow in a browser, with real SMTP: tests covered the API and the frontend's api, lib and hooks, not the pages
- Try the Blocked hosts and Takedowns pages in a browser: tests covered the API and the frontend's api, lib and hooks, not the pages

## Next actions

1. Upstream to the template: `TMPDIR` in `scripts/ram-target.sh`, test database data in tmpfs with a size cap and 1 GB shared memory in `scripts/test-db.sh`, the stale test database sweep in `testkit.rs`, the `restore_user` versioning fix, and the database URL masking fix with the exact `config_values` fuzz check
