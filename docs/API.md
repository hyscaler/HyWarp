# HTTP API

The contract between the embedded frontend (`frontend/`) and the server (`crates/hywarp-http`). Every change to it updates this file, the Rust handlers and the frontend client in the same change.

## Conventions

- JSON in and out, under `/api/v1`. Field names are `snake_case`
- Errors are RFC 7807 `application/problem+json`: `{"type": "about:blank", "title": "...", "status": 401, "detail": "..."}`. `detail` is safe to show to the user; nothing internal is ever in it
- Authentication is a server-side session in the `hywarp_session` cookie (`HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` when `PUBLIC_URL` is https). The browser never sees the token in JSON
- API tokens: `Authorization: Bearer <token>` acts as the token's owner, with no cookie and no CSRF token. `ApiToken` is `{"id", "user_id", "user_email", "name", "prefix", "created_at", "last_used_at", "expires_at"}`; tokens of disabled or deleted users, revoked or expired tokens answer `401`
- CSRF: every `POST`, `PUT`, `PATCH` and `DELETE` except `POST /api/v1/auth/login`, `POST /api/v1/auth/sign-up` and `POST /api/v1/setup/unlock` must send the session's token in the `X-CSRF-Token` header. The token comes from the login, session and unlock answers. A missing or wrong token answers `403`
- IDs are integers. Times are Unix seconds (`created_at`, `last_login_at`)
- `401` means "not signed in" (the frontend goes to `/sign-in`), `403` means "signed in but not allowed", `429` carries a `Retry-After` header in seconds

## Types

```ts
type Role = 'admin' | 'member'

interface User {
  id: number
  email: string
  name: string
  role: Role
  totp_enabled: boolean
  disabled: boolean
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  last_login_at: number | null
}

interface Session {
  user: User
  csrf_token: string
  // The two-factor policy covers the user and TOTP is off: until it is
  // on, every endpoint except the session, logout and /me/totp/setup and
  // /me/totp/enable answers 403
  totp_required: boolean
}

type WorkspaceRole = 'owner' | 'admin' | 'member' | 'viewer'

interface Workspace {
  id: number
  kind: 'personal' | 'organization'
  name: string
  // An organization's address; null for a personal workspace
  slug: string | null
  // The caller's role in it; the owner of a personal workspace is 'owner'
  role: WorkspaceRole
  created_at: number
}

interface Link {
  id: number
  workspace_id: number
  slug: string
  // SHORT_URL (PUBLIC_URL when unset) and the slug
  short_url: string
  target_url: string
  title: string
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  deleted_at: number | null
  deleted_by: number | null
  // Clicks counted so far (ADR 0013)
  clicks: number
}
```

## Health

| Method | Path | Answer |
| --- | --- | --- |
| GET | `/healthz` | `200 {"status": "ok", "version": "0.1.0"}` while the process serves, also in setup mode |
| GET | `/readyz` | `200 {"status": "ready"}` when the database answers, `503` problem otherwise or in setup mode |

## Setup (first run)

Available only while the server runs in setup mode (no configuration yet). Once installed, every setup route answers `404`. The answers are held on the server, keyed by the setup cookie, never in browser storage.

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| GET | `/api/v1/setup/status` | | `{"setup_required": true}` (also answered after install, with `false`) |
| POST | `/api/v1/setup/unlock` | `{"secret": "..."}` | `{"csrf_token": "..."}` and the `hywarp_setup` cookie. Wrong secret: `401`; too many tries: `429` |
| POST | `/api/v1/setup/server` | `{"public_url": "https://app.example.com", "bind_host": "127.0.0.1", "port": 8080, "behind_proxy": true}` | `204`, or `422` problem with `errors` |
| POST | `/api/v1/setup/database` | `{"kind": "sqlite", "path": "data/hywarp.db"}`, or `{"kind": "...", "url": "..."}` for a database server (below) | `204` after a live connection test, or `422` with `errors` |
| POST | `/api/v1/setup/admin` | `{"name": "...", "email": "...", "password": "..."}` | `204`, or `422` with `errors` |
| GET | `/api/v1/setup/review` | | `{"public_url", "bind_host", "port", "behind_proxy", "database": "sqlite:///srv/hywarp/data/hywarp.db", "admin_email"}`, a server's password masked |
| POST | `/api/v1/setup/install` | `{}` | `{"public_url": "..."}` once `.env` is written, migrations ran and the admin exists. The same process then serves the app; the frontend sends the user to `/sign-in` |

Database servers this build supports, as `kind` and the `url` it takes:

- `postgres`: `postgres://user:pass@host:5432/db`

A `422` from setup carries per-field messages: `{"type": "about:blank", "title": "Invalid input", "status": 422, "errors": {"port": "must be between 1 and 65535"}}`. Calling a step before unlocking answers `401`; calling `review` or `install` before every step is answered answers `409`.

## Metrics

`GET /metrics` answers Prometheus text (`text/plain; version=0.0.4`) for `Authorization: Bearer <METRICS_TOKEN>`: `hywarp_build_info`, `hywarp_start_time_seconds`, `hywarp_http_requests_total` by method, route pattern and status, the `hywarp_http_request_duration_seconds` histogram by method and route, `hywarp_redirects_total` (short link redirects, which are not routed requests) and `hywarp_clicks_lost_total` (clicks that could not be recorded). Without `METRICS_TOKEN` it answers `404`; with another token `401`; before setup `503`. Counters live in memory and start over with the server.

## Auth

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| POST | `/api/v1/auth/login` | `{"email", "password"}` | `Session`, or `{"mfa_required": true}` when the user has TOTP on (the cookie then holds a pending session that only `login/totp` accepts). Wrong credentials and disabled users: `401` with the same message. Too many failures: `429` |
| POST | `/api/v1/auth/login/totp` | `{"code": "123456"}` | `Session`. Wrong code: `401` |
| GET | `/api/v1/auth/session` | | `Session` or `401` |
| POST | `/api/v1/auth/logout` | | `204` and the cookie cleared |
| GET | `/api/v1/auth/sso` | | `{"enabled": true, "name": "..."}` or `{"enabled": false}` |
| GET | `/api/v1/auth/sso/start?redirect=/path` | | `303` to the provider (authorization code with PKCE, state and nonce). Off: `404`; the provider does not answer or its discovery document does not match: `502` |
| GET | `/api/v1/auth/sso/callback?code&state` | | `303` with the session cookie to the target, or to `/otp?redirect=...` for a user with TOTP; any failure `303` to `/sign-in?sso_error=` with `cancelled`, `expired`, `no_account`, `disabled`, `unverified` or `failed` |
| POST | `/api/v1/auth/password/forgot` | `{"email"}` | `202` whether or not the email has an account; one that has gets a link valid for an hour. 3 per email and 10 per address in 15 minutes: `429`. Without SMTP: `404` |
| POST | `/api/v1/auth/password/reset` | `{"token", "password"}` | `204`: the password is set, the email counts as confirmed, and every session ends. A used, expired or unknown link: `400`; a weak password: `422` |
| POST | `/api/v1/auth/verify` | `{"token"}` | `204`: the email is confirmed and the user can sign in. A used, expired or unknown link: `400` |
| POST | `/api/v1/auth/sign-up` | `{"name", "email", "password"}` | `201` and `Session` for a new member, signed in; with SMTP configured, `202` and `{"verification_required": true}` instead, for a taken email too (that address gets a note, a new one a confirmation link), and the member signs in after confirming. Invalid: `422`; email taken: `409`; more than 5 tries per address in 15 minutes: `429` |

## The signed-in user

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| PATCH | `/api/v1/me` | `{"name"}` | `User` |
| POST | `/api/v1/me/password` | `{"current_password", "new_password"}` | `204`; every other session of the user ends. Wrong current password: `422` |
| POST | `/api/v1/me/totp/setup` | | `{"secret": "BASE32", "otpauth_url": "otpauth://totp/..."}`; nothing is enabled yet |
| POST | `/api/v1/me/totp/enable` | `{"code"}` | `User` with `totp_enabled: true`. Wrong code: `422` |
| POST | `/api/v1/me/totp/disable` | `{"password"}` | `User` with `totp_enabled: false`. Wrong password: `422`; the two-factor policy covers the user: `403` |

Passwords: at least 12 characters, at most 256.

## Users (admins only, `403` otherwise)

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| GET | `/api/v1/users?page=1&per_page=20` | | `{"items": User[], "total": 42, "page": 1, "per_page": 20}`; `per_page` at most 100 |
| POST | `/api/v1/users` | `{"email", "name", "role", "password"}` | `201 User`. Email taken: `409` |
| PATCH | `/api/v1/users/{id}` | any of `{"name", "role", "disabled"}` | `User`. Disabling a user ends their sessions. An admin cannot demote or disable themselves, and the last active admin cannot be demoted or disabled: `409` |
| DELETE | `/api/v1/users/{id}` | | `204`. Deleting yourself or the last active admin: `409` |
| GET | `/api/v1/users/deleted?page=1&per_page=20` | | `{"items": [{"user": User, "deleted_at", "deleted_by"}], "total", "page", "per_page"}`, most recently deleted first |
| POST | `/api/v1/users/{id}/restore` | | `User`. Not deleted: `404`; a live user has the email now: `409` |
| GET | `/api/v1/users/{id}/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "email", "name", "role", "totp_enabled", "disabled"}]}`, oldest first; `change` is `created`, `updated`, `deleted` or `restored`. No versions: `404` |
| GET | `/api/v1/me/tokens` | | `{"items": ApiToken[]}`, newest first: the caller's tokens in use |
| POST | `/api/v1/me/tokens` | `{"name", "expires_in_days": 1..3650 or null}` | `201` and the `ApiToken` plus `"token"`, shown only this once. Only with a session, never with another token: `403` |
| DELETE | `/api/v1/me/tokens/{id}` | | `204`, or `404` for no such token of the caller's |
| GET | `/api/v1/tokens` | | `{"items": ApiToken[]}`: every token in use, for admins |
| DELETE | `/api/v1/tokens/{id}` | | `204`: an admin revokes anyone's token |
| GET | `/api/v1/audit?page=1&per_page=20` | | `{"items": [{"id", "created_at", "created_by", "created_by_email", "action", "target", "ip"}], "total", "page", "per_page"}`, newest first. Actions: `login`, `login.failed`, `logout`, `sign_up`, `password.changed`, `password.reset`, `login.sso`, `totp.enabled`, `totp.disabled`, `token.created`, `token.revoked`, `user.created`, `user.updated`, `user.deleted`, `user.restored`, `setup.completed`, `link.created`, `link.updated`, `link.deleted`, `link.restored` |

## Workspaces and links

Every link belongs to a workspace: the caller's personal workspace, or an organization they are a member of ([ADR 0011](adr/0011-organizations.md)). A workspace or link in a workspace the caller is not a member of answers `404`, for site admins too. API tokens act as their owner here.

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| GET | `/api/v1/workspaces` | | `{"items": Workspace[]}`, the personal workspace first, then organizations by name |
| GET | `/api/v1/workspaces/{id}/links?q=&page=1&per_page=20` | | `{"items": Link[], "total", "page", "per_page"}`, live links newest first; `q` matches the slug, target or title without regard to case. Every member |
| POST | `/api/v1/workspaces/{id}/links` | `{"target_url", "slug"?, "title"?}` | `201 Link`. Without a slug, or with an empty one, a 7 character slug is generated. Viewers: `403`; invalid or a slug taken: `422` with `errors`. More than `LINK_CREATE_PER_HOUR` (default 120) creations by the same user in an hour, by session and API tokens together: `429` with `Retry-After` |
| GET | `/api/v1/workspaces/{id}/links/deleted?page=1&per_page=20` | | `{"items": Link[], "total", "page", "per_page"}`, most recently deleted first. Admins and owners; others `403` |
| GET | `/api/v1/links/{id}` | | `Link`; deleted links `404` |
| PATCH | `/api/v1/links/{id}` | any of `{"slug", "target_url", "title"}` | `Link`. An empty slug leaves the slug as it is. Its creator, or an admin or owner; others `403`. A slug taken: `422` |
| DELETE | `/api/v1/links/{id}` | | `204`; the link stops redirecting and its slug is free. Same permission as `PATCH` |
| POST | `/api/v1/links/{id}/restore` | | `Link`. Same permission as `PATCH`. Not deleted: `404`; its slug was taken since: `409` |
| GET | `/api/v1/links/{id}/stats?days=30` | | Click statistics ([ADR 0013](adr/0013-click-statistics.md)), live or deleted link, every member (viewers too), others `404`: `{"link_id", "total", "from", "to", "range_clicks", "range_bots", "series": [{"day", "clicks", "bots"}], "referrers": [{"host", "clicks"}]}`. `total` is all time; the rest covers the last `days` UTC days (1 to 366, default 30, out of range values are clamped), today included, `from` and `to` as `YYYY-MM-DD`. `series` has one entry per day, zero days included; `bots` are the clicks that look like crawlers, link previews or command line clients. `referrers` are the 10 hosts with most clicks in the range, hosts only. A `days` that is not a number: `400` |
| GET | `/api/v1/links/{id}/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "slug", "target_url", "title"}]}`, oldest first, live or deleted. Every member |

Rules:

- Slugs: 1 to 64 letters, digits, `-` or `_`, case-sensitive, unique among live links across all workspaces. Names the application uses itself (`dashboard`, `api`, `sign-in` and others, `crates/hywarp-links`) are refused as reserved, without regard to case
- Targets: `http://` or `https://`, at most 2048 characters once encoded, no spaces, no user name or password, an ASCII host (an international name in its `xn--` form), and not this service's own host. Other non-ASCII characters are percent-encoded
- Titles: at most 200 characters, may be empty

## Redirects

`GET` or `HEAD` `/{slug}` for a live link in a live workspace answers `302` with `Location: <target_url>` and `Cache-Control: no-store`, so a changed target takes effect at once. A `GET` counts one click for the link, per UTC day, referrer host and bot flag and nothing else: no address, user agent or full referrer is kept. A `HEAD` is not counted. The counting happens after the answer is decided and never changes it; a click that cannot be recorded is logged and counted in `hywarp_clicks_lost_total`. Anything else outside the API (other methods, deeper paths, reserved names, unknown or deleted slugs) is the frontend, which shows its own not found page.

With `SHORT_URL` set ([ADR 0014](adr/0014-short-link-domain.md)) the redirect is also answered on that host, whose `Host` header is matched without regard to case, port or a trailing dot. There only `GET` or `HEAD` of `/healthz` and of a slug answer; everything else, an unknown slug included, is `404` with no cookie. The dashboard host answers as before, redirects included. A target pointing at either host is refused with `422`.
