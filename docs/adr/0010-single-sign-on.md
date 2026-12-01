# 0010: Single sign-on with OpenID Connect, claims checked over TLS

- Status: Accepted
- Date: 2026-11-27
- Amended by: [ADR 0024](0024-several-instances.md), 2026-12-01. The state of a sign-in under way is kept in the database under the state's SHA-256, not in memory, so the callback may reach any server; it is still used once and for ten minutes

## Context

Projects want sign-in with an organisation's identity provider. OpenID Connect is the common standard. Verifying ID token signatures needs a JOSE library: `jsonwebtoken` 12 needs either `aws-lc` (a C library that complicates the zig cross builds) or the `rsa` crate (an open RustSec advisory).

## Decision

- The authorization code flow with PKCE (S256), a random state (used once, valid ten minutes, kept in the database under its SHA-256, ADR 0024) and a nonce
- The ID token is taken from the provider's token endpoint, over TLS verified against the web PKI roots, with the client secret. OIDC Core 3.1.3.7 allows TLS server validation in place of the token's signature in exactly this case, so the claims are checked (issuer, audience, expiry, nonce) and the signature is not. The issuer, and the endpoints its discovery document names, must be HTTPS (plain HTTP only for a provider on the same machine, for tests)
- HTTP to the provider goes through `hyper-rustls` with the `ring` provider, which the template already uses, and a five-second timeout
- Accounts match by email, only when the provider says it is verified. `OIDC_CREATE_USERS` lets a first sign-in create a member; off by default. A user with TOTP still enters a code; the two-factor policy applies
- Failures redirect to the sign-in page with a short code; details go to the log

## Consequences

- Tokens are never accepted from the browser (no implicit flow), which is what makes skipping the signature safe; a future flow that receives tokens any other way must verify signatures first
- One provider per installation
