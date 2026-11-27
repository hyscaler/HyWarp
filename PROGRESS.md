# Progress

Last updated: 2026-11-27

## Current phase

**Created from the NetTantra Rust web application template.** The foundation is in place: the setup wizard, accounts, the admin screens and the options chosen at setup (HISTORY.md). HyWarp's own features are not started.

## Open setup steps

- Run the gates in docs/TESTING.md on a high-RAM build machine (`eval "$(scripts/ram-target.sh)"`): the Rust build and tests were not run during setup, to spare the laptop's SSD
- Set a real security contact in `SECURITY.md` (still `security@example.com`)
- Push `development` to `origin` (https://github.com/hyscaler/HyWarp) and check that GitHub Actions run on a first `test-*` tag; the workflow is new and has not run yet
- Choose the short-link domain and the project domain

## Next actions

1. Short links: a `links` table (slug, target URL, workspace, ADR 0009 columns), the redirect route, and create, edit and delete in the API and dashboard
2. Personal workspaces and organizations ([ADR 0011](docs/adr/0011-organizations.md)): workspaces, memberships with roles, invitations, the sign-up choice between individual and organization, and role checks on every link query
3. Click statistics
4. Plan the work in the private planning repository (`AGENTS.local.md`)
