# Coverage exclusions

Every piece of shipped code excluded from the 100% coverage gate ([ADR 0006](docs/adr/0006-full-test-coverage.md)) is listed here with its reason. Adding one needs review.

| File | Reason |
| --- | --- |
| `crates/hywarp/src/tty.rs` | Reads a password with echo off, which needs a real terminal that tests do not have. It holds only the terminal check and the hidden read; everything else is in the library and covered |

## Left out of mutation testing

Mutation testing ([docs/TESTING.md](docs/TESTING.md)) leaves out the files above and what is not measured below, and these, set in `.cargo/mutants.toml`:

| What | Reason |
| --- | --- |
| `crates/hywarp-service/src/windows.rs` | How a server is detached and ended on Windows. Only Windows compiles it and mutation testing runs on Linux, where no test can catch a change to it. The service tests hold it in the Windows test run |
| `argon2()` replaced by `Argon2::default()`, in `crates/hywarp-auth/src/lib.rs` | Changes nothing: the library's default is Argon2id, version 19, 19 MiB, 2 passes and 1 lane, the cost the function sets by hand. The `passwords` test pins that cost in the hash, so a change to either is seen |
| `19 * 1024` replaced by `19 / 1024` in `argon2()` | Changes nothing: 0 KiB is refused by the library, and the function then falls back to the same defaults |
| `\|\|` replaced by `&&` in `totp::verify` | Changes nothing: the early return for a code that is not six digits only saves work, since such a code never equals a generated one |

## Not measured

- `src/tests.rs`, `src/tests/` and `crates/*/tests/`: test code, whose only unexecuted lines are failure reports
- `crates/hywarp-db/src/testkit.rs`: test support behind the `testkit` feature, not in release builds
- `fuzz/`: run by the fuzzer, not the test suite
