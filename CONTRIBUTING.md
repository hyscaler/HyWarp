# Contributing to HyWarp

Bug reports, docs fixes, tests and code are welcome. This guide takes you from a fresh clone to an open pull request, then covers the rules every change follows.

Security reports never go into a public issue or pull request: see [SECURITY.md](SECURITY.md). Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

- Check [PROGRESS.md](PROGRESS.md): the change may be done, under way or planned
- For anything larger than a small fix, open an issue first and say what you plan to do, so the work is not done twice

## Your first pull request

You need Rust 1.99 or later, Node 24, Docker (for the test database servers) and git.

1. Fork the repository and clone your fork
2. Start the test database servers: `eval "$(scripts/test-db.sh up)"`
3. Run the tests: `cargo test --workspace` and `(cd frontend && npm ci && npm test)`
4. Make the change on a branch from `development`, with its tests in the same commit
5. Run every gate in [docs/TESTING.md](docs/TESTING.md)
6. Push the branch and open a pull request against `development`

Keep a pull request to one change, describe what changed and why, and reference the issue. Do not commit secrets; `.env` is git-ignored and stays that way.

## The rules every change follows

- **Security comes first** ([docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md)): no `unsafe`, no SQL built from strings, and every parser of untrusted input has a fuzz target
- **Full coverage**: 100% of lines, regions and functions, and no surviving mutants in changed code. A bug fix starts with a failing test
- **Portable SQL**: every query runs unchanged on each supported database ([ADR 0004](docs/adr/0004-portable-sql.md))
- **Keep the code lean**: no speculative helpers, unused dependencies or leftover placeholders
- **Architecture decisions get an ADR** in `docs/adr/`; say so in the issue before writing one
- **New dependencies** pass `cargo deny check` and `cargo vet`, and need a reason in the pull request

## Style

- Rust: `cargo fmt`, the workspace's lints, and the patterns of the surrounding code
- Every source file starts with an `SPDX-License-Identifier:` line naming the license in `Cargo.toml`
- Markdown: one line per paragraph or list item, no horizontal rules, and no long dashes or double hyphens as punctuation
- Commit messages: a short subject saying what changed, and a body when the why is not obvious

## License of contributions

HyWarp is licensed under AGPL-3.0-or-later ([LICENSE](LICENSE)). A contribution is offered under that license, and by opening a pull request you confirm that you wrote it or otherwise have the right to submit it under that license.
