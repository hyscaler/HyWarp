# 0006: Full test coverage

- Status: Accepted
- Date: 2026-11-15

## Context

HyScribe holds itself to 100% line and region coverage with mutation testing, and it pays off: error paths are where bugs and vulnerabilities hide, and they are exactly what untested code skips.

## Decision

- 100% of lines, regions and functions in shipped Rust code, enforced before every push (docs/TESTING.md)
- No surviving mutants (cargo-mutants) in the code a pull request changes
- Fuzz targets for every parser of untrusted input
- 100% of the frontend's api, lib, stores and hooks
- Exclusions only with a reason in `coverage-exclusions.md`
- Code is shaped to be testable: injected clock and randomness, `run(Context)` instead of reading the process directly, fault injection through the database rather than test hooks

## Consequences

- Tests are part of every change, not a follow-up
- Some code is written with combinators rather than `?` so every branch is reachable (docs/TESTING.md)
