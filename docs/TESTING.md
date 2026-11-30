# Testing

Every change ships with its tests (ADR 0006). Run the gates below before every push.

GitHub Actions (`.github/workflows/ci.yml`) runs them only for tags. Push a `test-<name>` tag (for example `test-windows-paths`) to run every gate and build the archives in CI without releasing; a `vX.Y.Z` tag does the same and publishes a GitHub release. Other tags, branch pushes and pull requests start no run.

## The gates

| Gate | Command | Bar |
| --- | --- | --- |
| Rust tests | `cargo test --workspace` | All pass, on SQLite and every supported database server; CI also runs them and clippy on macOS and Windows, on SQLite |
| Coverage | `cargo llvm-cov --workspace --ignore-filename-regex '/tests/\|/tests\.rs$\|/testkit\.rs$\|/tty\.rs$' --fail-under-lines 100 --fail-under-regions 100 --fail-under-functions 100` | 100% of lines, regions and functions |
| Mutation | `env -u CARGO_TARGET_DIR -u HYWARP_TEST_POSTGRES_URL cargo mutants --workspace --in-diff <diff>` | No surviving mutant in changed code |
| Fuzzing | `cd fuzz && cargo +nightly fuzz run <target> -- -max_total_time=60` | No crash; CI builds the targets once and runs each for a minute in a job of its own |
| Frontend | `cd frontend && npm run lint && npm run typecheck && npm run test:coverage` | 100% of `src/api`, `src/lib`, `src/stores`, `src/hooks` |
| Lints | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `scripts/check-spdx.sh` | Clean |
| Supply chain | `cargo deny check`, `cargo audit`, `cargo vet`, gitleaks | Clean |
| Release | `scripts/package.sh` and `scripts/smoke-test.sh --boot` | The archive installs, sets up and serves, also when the system starts it at boot; CI checks one archive each on Linux, macOS and Windows |

Mutation testing builds each job in its own copy of the tree under `TMPDIR` (in RAM after `scripts/ram-target.sh`), so `CARGO_TARGET_DIR` must be unset for it: with one shared target folder, parallel jobs overwrite each other's builds and a job can test another mutant. It runs on SQLite alone, since every mutant runs the whole suite and each PostgreSQL test makes a database; the PostgreSQL paths are held by the tests and the coverage run. `.cargo/mutants.toml` leaves out what the coverage gate leaves out, the code only Windows compiles, and the few mutants that change nothing a test could see; `coverage-exclusions.md` lists each with its reason.

Before the first release there is no earlier tag to compare with, so CI mutates the whole codebase, in 24 shards. To do the same here, leave out `--in-diff`.

A mutant that makes the tests hang is caught only by the timeout, which counts as a failure. So no test waits without a limit: a test that starts a server, follows a log or runs a command gives up after some seconds and fails. The floor of the timeout is two minutes (`minimum_test_timeout`), which leaves those limits time to end the run with a failed test.

Coverage needs `llvm-tools-preview` (rustup) or, with Homebrew's Rust, `LLVM_COV` and `LLVM_PROFDATA` pointing at `$(brew --prefix llvm)/bin`.

## Build in RAM

A Rust build writes many gigabytes, and repeated builds, coverage and mutation runs wear out SSDs. Heavy work runs on build machines with plenty of RAM (at least 32 GB; 64 GB or more for parallel agents and mutation testing), with cargo's output in RAM:

```sh
eval "$(scripts/ram-target.sh)"   # CARGO_TARGET_DIR and TMPDIR in /dev/shm, one folder per working copy
scripts/ram-target.sh clean       # when done
```

A laptop without that much RAM runs single tests, not full builds, coverage or mutation testing.

CI runs on GitHub-hosted runners (`.github/workflows/ci.yml`): throwaway VMs, so their jobs build on the runner disk rather than in RAM.

## Databases

SQLite needs nothing and always runs. `hywarp_db::testkit` creates a fresh database per test, so tests never share state.

`eval "$(scripts/test-db.sh up)"` starts the database servers in Docker, with their data in RAM (at most `HYWARP_TEST_DB_RAM`, default 48g), and exports their URLs; the database tests then run against each. The first test of a run drops test databases more than 30 minutes old, since tests cannot drop their own while their pool is open. Without them only SQLite runs, which is not enough to push.

| Server | Image | Port | Variable |
| --- | --- | --- | --- |
| PostgreSQL | `postgres:17-alpine` | 55432 | `HYWARP_TEST_POSTGRES_URL` |

## How the code is tested

- **In process first.** The binary's `main.rs` only gathers its inputs; `hywarp::run(Context)` takes arguments, environment, folder, input and output, so every command is tested without a process. The HTTP layer is tested through the real router with `tower::ServiceExt::oneshot`
- **Real processes for what only a process can show**: `crates/hywarp/tests/binary.rs` runs the built binary (foreground server, background service, piped setup, file modes). The service crate runs its own test binary as a fixture server
- **Time and randomness are injected** through `hywarp_http::Runtime`, so tests move the clock (expiry, rate-limit windows, TOTP steps) and can make randomness fail
- **Faults are real.** SQLite triggers (`RAISE(ABORT)` before one kind of statement) and wrong-typed values make a chosen query fail in the middle of a request, so every error path runs without test hooks in shipped code. File permission tests use mode 000 and skip themselves as root
- **Every engine** runs the same database tests, and a guard test keeps engine-specific SQL out of the queries and their parameters in order

## Writing code that can reach 100%

Region coverage counts every branch the compiler makes, including each `?` and each closure:

- Prefer combinators (`map`, `and_then`, `map_err` with a named function) over `?` on errors that cannot happen in a test
- Pass named functions (`map_err(config_error)`) rather than closures where the error path cannot be triggered
- Compute `tracing` field values outside the macro; the macro skips them when nothing listens
- A function compiled into two binaries (the in-process tests and the real binary) must be fully covered by one of them: llvm-cov takes the best copy, not the union. Cover the in-process copy completely
- An exclusion needs a reason in `coverage-exclusions.md` and review

## Where tests live

- Unit and in-process tests: `src/tests.rs` or `src/tests/` next to the code, excluded from the coverage count
- Process tests: `crates/hywarp/tests/`
- Fuzz targets: `fuzz/fuzz_targets/`
- Frontend: `*.test.ts(x)` beside the code
