# HyWarp

An open source (AGPL-3.0-or-later), self-hosted URL shortener by NetTantra Technologies, published at https://github.com/hyscaler/HyWarp. One self-contained binary serves the redirects, an API and an embedded shadcn-admin dashboard, runs itself as a service, and sets itself up through a wizard.

## Objective

- Short links with custom or generated slugs, fast redirects and click statistics
- Personal workspaces and organizations ([ADR 0011](docs/adr/0011-organizations.md)): every user has a personal workspace and can belong to many organizations; joining an existing organization is by invitation only; organization roles are Owner, Admin, Member and Viewer; a link can be changed by its creator or by an Admin or Owner; the site admin role is separate and sees no organization's links without membership
- Links created from scripts through personal API tokens

These instructions override the NestJS conventions in the parent folder's CLAUDE.md: this repository is Rust, not Node.

## Read first

1. [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md): the top priority and its rules
2. [PROGRESS.md](PROGRESS.md): status and next actions
3. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): the crates and how a request flows
4. [docs/API.md](docs/API.md): the HTTP contract the frontend and backend share
5. [docs/TESTING.md](docs/TESTING.md): the gates every change passes
6. `AGENTS.local.md`, when it exists (git-ignored; `CLAUDE.local.md` and `GEMINI.local.md` link to it): it names the private planning repository, cloned under `repos/`. Plans, customer details and anything else not meant for the public go there, never into this repository

## Commands

- Test databases: `eval "$(scripts/test-db.sh up)"` starts the database servers in Docker and exports their `HYWARP_TEST_*_URL` (without them only SQLite is tested)
- Tests: `cargo test --workspace`; frontend: `cd frontend && npm ci && npm test`
- Coverage gate: `cargo llvm-cov --workspace --ignore-filename-regex '/tests/|/tests\.rs$|/testkit\.rs$|/tty\.rs$' --fail-under-lines 100 --fail-under-regions 100 --fail-under-functions 100`
- Lints: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `scripts/check-spdx.sh`
- Supply chain: `cargo deny check`, `cargo audit`, `cargo vet`
- Mutation testing: `env -u CARGO_TARGET_DIR -u HYWARP_TEST_POSTGRES_URL cargo mutants --workspace` (docs/TESTING.md)
- Fuzzing (nightly): `cd fuzz && cargo +nightly fuzz run <target>`
- Run it: `cd frontend && npm run build`, then `cargo run -p hywarp` (setup mode on first start) and `npm run dev` in `frontend/` for live reload against it
- Release archive: `scripts/package.sh x86_64-unknown-linux-musl dist`, then `scripts/smoke-test.sh dist/hywarp_*_linux_amd64.tar.gz`

## Skills

Shared by every agent: the files live in `.agents/skills/<name>/SKILL.md` (front matter `name` and `description`, then the instructions), and `.claude/skills`, `.gemini/skills` and `.codex/skills` link to that folder. An agent without skill support reads the `SKILL.md` and follows it. New skills go in `.agents/skills/`; never replace a link with a copy.

- `disk-wear`: SSD wear from SMART data on this machine and the build servers, compared with the last readings and recorded privately; a daily scheduled task

## Working rules

- **Security is the first priority** (ADR 0005). When security conflicts with anything else, security wins. `unsafe_code` is forbidden, SQL is only ever `&'static str` with bound parameters, secrets never reach logs, every parser of untrusted input gets a fuzz target
- **Full test coverage** (ADR 0006): every change ships with its tests; 100% of lines, regions and functions; no surviving mutants in changed code; a bug fix starts with a failing test; an exclusion needs a reason in `coverage-exclusions.md`
- **One binary** (ADR 0002): no runtime dependency except the database. Everything an installation writes stays in its folder (`.env`, `data/`, `logs/`, `run/`), private to its user
- Docker is optional: the `Dockerfile` builds an image of the same binary
- **Portable SQL** (ADR 0004, ADR 0008): every query runs on every supported engine; each migration exists for each; tests run against each
- The frontend is shadcn-admin with the stone base color and a bronze primary, ring and sidebar highlight in `frontend/src/styles/colors.css` (ADR 0007). API calls go through `frontend/src/api/`; `docs/API.md` changes together with the code on both sides
- The clippy deny list in `Cargo.toml` holds: no `unwrap`, `expect`, `panic`, indexing or string slicing in shipped code (tests may allow them)
- Every source file starts with `SPDX-License-Identifier:` and the license in `Cargo.toml` (`scripts/check-spdx.sh`)
- **Record keeping** (ADR 0009): every table of records has `created_at` and `updated_at`; every change goes through `Change { at, by }`
- New tables keep `created_by` and `updated_by` like `users`
- New tables are deleted softly like `users`: `deleted_at`, `deleted_by`, `deleted_id`, the live filter on every query, and a restore
- New tables keep a `<table>_history` of every create, update and delete like `users_history`, never copying secrets
- **Build in RAM**: Rust builds wear out SSDs. Full builds, coverage and mutation testing run on high-RAM build machines with `eval "$(scripts/ram-target.sh)"` (docs/TESTING.md), never on a laptop's disk
- Architectural choices get an ADR in `docs/adr/`
- Work on the `development` branch; `main` only receives reviewed merges
- CI is GitHub Actions (`.github/workflows/ci.yml`) and runs only for `test-*` and `vX.Y.Z` tags: run the gates locally before pushing
- After meaningful work, update `PROGRESS.md` and add a dated entry to `HISTORY.md` for decisions or milestones
- Keep the code lean: no speculative helpers, unused dependencies or leftover placeholders

## Template

- Created from `git@code.nettantra.com:templates/rust-web-application-template.git` (`development` at `132671b`), recorded in `.nt-template.json`
- Template updates come in through `nt-project-sync-from-template`; generic fixes belong upstream in the template (`nt-template-update-from-project`)
- The `template` git remote points at the template repository
