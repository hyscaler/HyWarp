# History

Dated log of decisions and milestones, newest first. Link ADRs where they exist.

## 2026-11-28: Organizations

- Organizations as decided in [ADR 0011](docs/adr/0011-organizations.md), with the details in [ADR 0012](docs/adr/0012-organization-details.md): created from the dashboard or at sign-up (the creator is Owner, a taken slug is a field error, never a join), renamed, deleted softly and restored by Owners, with history
- Invitations by email only: single use, a week long, bound to the invited email, stored as the SHA-256 of their token, 20 per inviter per 15 minutes, listed and revoked by Admins and Owners. A sign-up from an invitation starts confirmed and joins at once
- Members: listed by every member, roles changed and members removed by Admins and Owners (only Owners touch Owners), leaving for everyone; the last Owner stays. Migration 0007 gives memberships an ID and soft removal, and adds history for workspaces, memberships and invitations
- Every route answers `404` to non-members, site admins included; tests run each role against each action on SQLite and PostgreSQL. A new fuzz target covers organization slugs
- Frontend: an Organizations page, organization settings with members and invitations, the `/invite` page, the sign-up fields and a "Create organization" entry in the Links page's workspace switcher

## 2026-11-27: Short links and personal workspaces

- Workspaces, memberships, links and link history (migration 0006). Every user gets a personal workspace, as its owner, in the same transaction that creates them; users made before the migration get theirs from it. Organizations share the tables ([ADR 0011](docs/adr/0011-organizations.md)) and have no API yet
- Links answer at `/{slug}` with a `302` and `no-store`. Slugs are one case-sensitive address space across workspaces, and names the application uses are reserved; a test keeps every frontend route reserved. Generated slugs are 7 characters from a 32 letter alphabet without `0`, `1`, `l` and `o`
- Targets refuse credentials in the URL and this service's own host (no chained short links), need an ASCII host, and are percent-encoded so they are always a valid `Location` header
- The rules live in the new `hywarp-links` crate, with no I/O, and have a fuzz target
- `scripts/ram-target.sh` now also points `TMPDIR` at RAM: the tests' SQLite files and `cargo install` builds were going to `/tmp`, which is on disk on the build servers. A generic fix for the template
- The dashboard's Links page: a workspace switcher (shown with more than one workspace), search, paging, create and edit with a generated slug when none is given, copy, delete, history, and deleted links with restore for admins and owners. Controls follow the caller's role (`frontend/src/lib/permissions.ts`); the server decides
- Restoring a link that is not deleted keeps no version. The template's `restore_user` has the same flaw (it records a `restored` version and touches `updated_at`); to fix upstream

## 2026-11-27: Created from the template

- Created from `git@code.nettantra.com:templates/rust-web-application-template.git` (`development` at `132671b`) with `scripts/init-project.sh`: name `hywarp`, display name HyWarp, repository https://github.com/hyscaler/HyWarp, license `AGPL-3.0-or-later`, open source yes, PostgreSQL yes, MySQL and MariaDB no, landing page yes, self sign-up yes, email yes, single sign-on yes, two-factor sign-in optional, audit log yes, API tokens yes, metrics yes, record authors yes, soft deletes yes, history yes, base color stone, theme system, port 8080, sign-ins last 168 hours without use and 30 days at most, start-at-boot files yes, macOS archives no, Windows archives no, Docker yes
- The private planning repository `git@code.nettantra.com:hywarp/hywarp-planning.git` was filled from the planning template and pushed on `development`; it is named in the git-ignored `AGENTS.local.md` and cloned into `repos/`
- Bronze branding: Stone grays with a bronze primary, ring and sidebar highlight, checked for WCAG AA contrast in light and dark themes
- CI moved from the template's GitLab pipeline to GitHub Actions (`.github/workflows/ci.yml`), which run only for `test-*` and `vX.Y.Z` tags and publish GitHub releases. Jobs build on the runners' own disks: GitHub-hosted runners are throwaway VMs
- Personal workspaces and organizations designed with the requester ([ADR 0011](docs/adr/0011-organizations.md)): many organizations per user, joining by invitation only, Owner, Admin, Member and Viewer roles, links changeable by their creator or an Admin or Owner, and site admins kept out of organization links
- Open: the Rust gates were not run during setup; the security contact is a placeholder; the domains are not chosen
