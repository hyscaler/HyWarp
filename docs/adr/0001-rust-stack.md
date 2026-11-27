# 0001: Rust stack

- Status: Accepted
- Date: 2026-11-15

## Context

The template must produce a single, small, fast binary that serves HTTP, talks to SQLite and database servers, and runs on Linux, macOS and Windows, with a toolchain that makes whole classes of bugs impossible.

## Decision

- Rust, edition 2024, stable toolchain, `rust-version` 1.99
- tokio for the async runtime, axum and tower for HTTP
- sqlx (its `Any` driver) for both databases, with runtime queries
- clap for the command line, tracing and tracing-subscriber for logs (JSON or text)
- argon2, hmac and sha1/sha2 from RustCrypto for passwords and TOTP; rustls with webpki roots for database TLS, so no OpenSSL is linked
- Static musl builds for Linux; cargo-zigbuild cross-compiles every platform from one Linux machine

## Consequences

- Memory safety and `forbid(unsafe_code)` across the workspace
- No compile-time SQL checking (sqlx's macros need one database); integration tests against both engines make up for it
- Bundled SQLite and ring are C, which is why cross builds need zig
