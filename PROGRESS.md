# Progress

Last updated: 2026-11-27

## Current phase

**Short links work through the API.** Personal workspaces, links (create, list and search, edit, soft delete, restore, history) and the `/{slug}` redirect are built and pass every gate: 100% coverage on SQLite and PostgreSQL, no surviving mutants, and the new `links` fuzz target. The dashboard pages are next.

## Open setup steps

- Set a real security contact in `SECURITY.md` (still `security@example.com`)
- Push `development` to `origin` (https://github.com/hyscaler/HyWarp) and check that GitHub Actions run on a first `test-*` tag; the workflow is new and has not run yet
- Choose the short-link domain and the project domain

## Next actions

1. Dashboard: a links page (list, search, create, edit, copy, delete, restore, history) with a workspace switcher
2. Organizations ([ADR 0011](docs/adr/0011-organizations.md)): creating one at sign-up or later, invitations by email, members and roles, leaving and removal (soft, with history)
3. Click statistics
4. A rate limit on link creation, against spam from self sign-ups
5. An optional separate short-link domain (`SHORT_URL`), so links can live on a short host apart from the dashboard
6. Upstream to the template: `TMPDIR` in `scripts/ram-target.sh`, and the `restore_user` versioning fix
