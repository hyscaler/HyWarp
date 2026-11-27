# 0005: Security first

- Status: Accepted
- Date: 2026-11-15

## Context

Applications built from this template hold accounts and business data and are reachable from networks. A shortcut taken in the template is copied into every project.

## Decision

Security wins over convenience, speed and compatibility. Concretely (docs/SECURITY_MODEL.md has the full list):

- `forbid(unsafe_code)`, and a clippy deny list against panics in shipped code
- No string-built SQL; secrets never logged; every parser of untrusted input fuzzed
- Argon2id passwords, hashed session tokens, CSRF tokens, rate limits, TOTP, strict security headers
- Supply chain gates: cargo-deny, cargo-audit, cargo-vet, gitleaks, `npm audit`
- Accepted risks are written down with a reason (deny.toml) and revisited

## Consequences

- More work per feature, paid once in the template
- Some conveniences (inline scripts, string-built queries, running as root) are not available
