# History

Dated log of decisions and milestones, newest first. Link ADRs where they exist.

## 2026-11-27: Created from the template

- Created from `git@code.nettantra.com:templates/rust-web-application-template.git` (`development` at `132671b`) with `scripts/init-project.sh`: name `hywarp`, display name HyWarp, repository https://github.com/hyscaler/HyWarp, license `AGPL-3.0-or-later`, open source yes, PostgreSQL yes, MySQL and MariaDB no, landing page yes, self sign-up yes, email yes, single sign-on yes, two-factor sign-in optional, audit log yes, API tokens yes, metrics yes, record authors yes, soft deletes yes, history yes, base color stone, theme system, port 8080, sign-ins last 168 hours without use and 30 days at most, start-at-boot files yes, macOS archives no, Windows archives no, Docker yes
- The private planning repository `git@code.nettantra.com:hywarp/hywarp-planning.git` was filled from the planning template and pushed on `development`; it is named in the git-ignored `AGENTS.local.md` and cloned into `repos/`
- Bronze branding: Stone grays with a bronze primary, ring and sidebar highlight, checked for WCAG AA contrast in light and dark themes
- CI moved from the template's GitLab pipeline to GitHub Actions (`.github/workflows/ci.yml`), which run only for `test-*` and `vX.Y.Z` tags and publish GitHub releases. Jobs build on the runners' own disks: GitHub-hosted runners are throwaway VMs
- Personal workspaces and organizations designed with the requester ([ADR 0011](docs/adr/0011-organizations.md)): many organizations per user, joining by invitation only, Owner, Admin, Member and Viewer roles, links changeable by their creator or an Admin or Owner, and site admins kept out of organization links
- Open: the Rust gates were not run during setup; the security contact is a placeholder; the domains are not chosen
