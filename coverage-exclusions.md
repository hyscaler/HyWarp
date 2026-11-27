# Coverage exclusions

Every piece of shipped code excluded from the 100% coverage gate ([ADR 0006](docs/adr/0006-full-test-coverage.md)) is listed here with its reason. Adding one needs review.

| File | Reason |
| --- | --- |
| `crates/hywarp/src/tty.rs` | Reads a password with echo off, which needs a real terminal that tests do not have. It holds only the terminal check and the hidden read; everything else is in the library and covered |

## Not measured

- `src/tests.rs`, `src/tests/` and `crates/*/tests/`: test code, whose only unexecuted lines are failure reports
- `crates/hywarp-db/src/testkit.rs`: test support behind the `testkit` feature, not in release builds
- `fuzz/`: run by the fuzzer, not the test suite
