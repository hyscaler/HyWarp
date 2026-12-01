# HTTP API

The contract between the embedded frontend (`frontend/`) and the server (`crates/hywarp-http`). Every change to it updates this file, the Rust handlers and the frontend client in the same change.

## Conventions

- JSON in and out, under `/api/v1`. Field names are `snake_case`
- Errors are RFC 7807 `application/problem+json`: `{"type": "about:blank", "title": "...", "status": 401, "detail": "..."}`. `detail` is safe to show to the user; nothing internal is ever in it
- Authentication is a server-side session in the `hywarp_session` cookie (`HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` when `PUBLIC_URL` is https). The browser never sees the token in JSON
- API tokens: `Authorization: Bearer <token>` acts as the token's owner, with no cookie and no CSRF token. `ApiToken` is `{"id", "user_id", "user_email", "name", "prefix", "created_at", "last_used_at", "expires_at"}`; tokens of disabled or deleted users, revoked or expired tokens answer `401`
- Organization tokens ([ADR 0026](adr/0026-organization-tokens.md)): `Authorization: Bearer hywarp-org_...` acts in one organization with the token's own role (`admin`, `member` or `viewer`), only on that organization's links, tags and statistics (the routes under "Workspaces and links" except `GET /api/v1/workspaces`). Every other route answers such a token `403`; another workspace answers `404`; a revoked or expired token, or one of a deleted organization, `401`. A token's changes store its ID negated in `created_by`, `updated_by`, `deleted_by` and `changed_by`, and its audit events carry its name in `token_name`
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
  // What an organization says about itself; '' when it says nothing
  description: string
  // Where members load its logo from, `/api/v1/organizations/{id}/logo?v=...`;
  // null without one
  logo: string | null
  // An organization's link defaults (ADR 0025); null for a personal
  // workspace
  link_defaults: {
    // Days from creation to expiry; null for never
    expiry_days: number | null
    mobile_only: boolean
    // Whether Members choose slugs; Admins and Owners always may
    members_custom_slugs: boolean
  } | null
}

// A member of an organization, with their account's email and name
interface Member {
  user_id: number
  email: string
  name: string
  role: WorkspaceRole
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
}

// An invitation not accepted or revoked yet; expired ones are listed too
interface Invitation {
  id: number
  workspace_id: number
  email: string
  role: WorkspaceRole
  created_at: number
  created_by: number | null
  expires_at: number
  // When its link last went out; null for invitations older than this field
  sent_at: number | null
  // What became of that. By email: 'pending', then 'sent' (the mail server
  // took it) or 'failed'. 'link': the server sends no email and gave the
  // link to the inviter
  send_status: 'pending' | 'sent' | 'failed' | 'link' | null
  // The invitation's link: only in the answer to creating it or sending it
  // again, and only when the server sends no email. null everywhere else
  link: string | null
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
  // Unix seconds the link stops redirecting at; null for never (ADR 0015)
  expires_at: number | null
  // Switched off by hand (ADR 0015)
  disabled: boolean
  // Only phones and tablets are redirected; other visitors get the QR code
  // of the short link (ADR 0021)
  mobile_only: boolean
  // Derived: "taken_down" wins over "blocked" (its target's host is
  // blocked, ADR 0016), "blocked" over "disabled", and "disabled" over
  // "expired"
  status: "active" | "expired" | "disabled" | "blocked" | "taken_down"
  // Clicks counted so far (ADR 0013)
  clicks: number
  // While a site admin has taken the link down (ADR 0016); null otherwise.
  // `reason` is shown to the link's creator and the workspace's admins and
  // owners, null for everyone else
  takedown: { taken_down_at: number; reason: string | null } | null
}

// A blocked host pattern (ADR 0016)
interface BlockedHost {
  id: number
  pattern: string
  reason: string
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  deleted_at: number | null
  deleted_by: number | null
}

// A takedown of one link: only its slug, target and workspace name
interface Takedown {
  id: number
  link_id: number
  slug: string
  target_url: string
  workspace_name: string
  reason: string
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  lifted_at: number | null
  lifted_by: number | null
}
```

## Health

| Method | Path | Answer |
| --- | --- | --- |
| GET | `/healthz` | `200 {"status": "ok", "version": "0.2.2"}` while the process serves, also in setup mode |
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
| POST | `/api/v1/setup/install` | `{}` | `{"public_url": "...", "joined": false}` once `.env` is written, migrations ran and the admin exists. `joined` is `true` when the database had an admin already, made by another server's install: no account was created, and the existing admin signs in (ADR 0024). The same process then serves the app; the frontend sends the user to `/sign-in` |

Database servers this build supports, as `kind` and the `url` it takes:

- `postgres`: `postgres://user:pass@host:5432/db`

A `422` from setup carries per-field messages: `{"type": "about:blank", "title": "Invalid input", "status": 422, "errors": {"port": "Use a port between 1 and 65535."}}`. Calling a step before unlocking answers `401`; calling `review` or `install` before every step is answered answers `409`.

## Metrics

`GET /metrics` answers Prometheus text (`text/plain; version=0.0.4`) for `Authorization: Bearer <METRICS_TOKEN>`: `hywarp_build_info`, `hywarp_start_time_seconds`, `hywarp_http_requests_total` by method, route pattern and status, the `hywarp_http_request_duration_seconds` histogram by method and route, `hywarp_redirects_total` (short link redirects, which are not routed requests) and `hywarp_clicks_lost_total` (clicks that could not be recorded). Without `METRICS_TOKEN` it answers `404`; with another token `401`; before setup `503`. Counters live in memory and start over with the server.

## Auth

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| POST | `/api/v1/auth/login` | `{"email", "password", "captcha_token"?}` | `Session`, or `{"mfa_required": true}` when the user has TOTP on (the cookie then holds a pending session that only `login/totp` accepts). Wrong credentials and disabled users: `401` with the same message. Too many failures: `429`. With a CAPTCHA on, once the address or the account has 3 failed sign-ins in 15 minutes: `422` on `captcha_token` without a good token, before the password is looked at |
| POST | `/api/v1/auth/login/totp` | `{"code": "123456"}` | `Session`. Wrong code: `401` |
| GET | `/api/v1/auth/session` | | `Session` or `401` |
| POST | `/api/v1/auth/logout` | | `204` and the cookie cleared |
| GET | `/api/v1/auth/captcha` | | `{"enabled": true, "provider": "turnstile" \| "hcaptcha" \| "recaptcha", "site_key": "..."}` or `{"enabled": false}`. Never the secret key |
| GET | `/api/v1/auth/sso` | | `{"enabled": true, "name": "..."}` or `{"enabled": false}` |
| GET | `/api/v1/site` | | `{"public_url": "https://links.example", "short_url": "https://go.example", "privacy_url": "/privacy"}`: the installation's own addresses, `PUBLIC_URL` (where the dashboard and this API live) and the origin of its short links (`SHORT_URL`, else the same as `public_url`), and where its privacy policy is (`PRIVACY_URL`, a path on this server or an `https://` address, or `null`). No session needed; `Cache-Control: public, max-age=300`. Answered on the dashboard host only, like the rest of the API (ADR 0014). In setup mode nothing is configured yet: all three are `null` and the answer is `no-store` (ADR 0027) |
| GET | `/api/v1/auth/sso/start?redirect=/path` | | `303` to the provider (authorization code with PKCE, state and nonce). Off: `404`; the provider does not answer or its discovery document does not match: `502` |
| GET | `/api/v1/auth/sso/callback?code&state` | | `303` with the session cookie to the target, or to `/otp?redirect=...` for a user with TOTP; any failure `303` to `/sign-in?sso_error=` with `cancelled`, `expired`, `no_account`, `disabled`, `unverified` or `failed` |
| POST | `/api/v1/auth/password/forgot` | `{"email", "captcha_token"?}` | `202` whether or not the email has an account; one that has gets a link valid for an hour. 3 per email and 10 per address in 15 minutes: `429`. Without SMTP: `404`. With a CAPTCHA on, `422` on `captcha_token` without a good token, the same for every email; such a request counts against the address only |
| POST | `/api/v1/auth/password/reset` | `{"token", "password"}` | `204`: the password is set, the email counts as confirmed, and every session ends. A used, expired or unknown link: `400`; a weak password: `422` |
| POST | `/api/v1/auth/verify` | `{"token"}` | `204`: the email is confirmed and the user can sign in. A used, expired or unknown link: `400` |
| POST | `/api/v1/auth/sign-up` | `{"name", "email", "password", "organization_name"?, "organization_slug"?, "invitation"?, "captcha_token"?}` | `201` and `Session` for a new member, signed in; with SMTP configured, `202` and `{"verification_required": true}` instead, for a taken email too (that address gets a note, a new one a confirmation link), and the member signs in after confirming. With `organization_name` an organization is created with the new member as its Owner (the slug is made from the name when not sent); a slug already taken is `422` on `organization_slug` (or `organization_name` when the slug was made from it), never a join. With `invitation` (the token of an invitation sent to this email) the account starts confirmed, joins that organization and is signed in: `201` also with SMTP. An invitation that is used, expired or unknown: `400`; for another email: `422` on `email`. Invalid: `422`; email taken: `409`; more than 5 tries per address in 15 minutes: `429`. With a CAPTCHA on, `422` on `captcha_token` without a good token, with an invitation too |

### CAPTCHA

Off unless the server is configured with a provider (ADR 0020, docs/DEPLOYMENT.md); then `GET /api/v1/auth/captcha` says which, and the three forms above take the token the provider's widget gave the browser in `captcha_token`. Sign-up and the reset request always need it; sign-in only after failed attempts. Other requests never do: API tokens, redirects, `login/totp`, single sign-on, and the links sent by email.

| Answer | When | `errors.captcha_token` or `detail` |
| --- | --- | --- |
| `422` | No token, or an empty one | "Complete the challenge to continue." |
| `422` | The provider refused the token | "The challenge was not passed. Try it again." |
| `422` | The token was used before or is too old | "The challenge expired or was already used. Complete it again." |
| `503` | The provider could not be asked or gave no verdict | "The challenge could not be checked. Try again in a moment." |

A `422` has the shape of every other field error. A token passes once, so the page starts a fresh challenge after any refused submit. The check comes before any lookup by email, password hash or email sent.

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
| DELETE | `/api/v1/users/{id}` | | `204`. Deleting yourself or the last active admin: `409`. In the same write, each live organization the user was the only live Owner of passes to its longest-standing live Admin, else Member (never a Viewer); with no other live member it is deleted softly with them; with Viewers only it is left without an Owner for the repair below ([ADR 0012](adr/0012-organization-details.md)). Restoring the user undoes none of this |
| GET | `/api/v1/admin/organizations/ownerless` | | `{"items": [{"id", "name", "slug", "created_at", "members": Member[]}]}`: live organizations without a live Owner, by name, with their live members. Never their links |
| POST | `/api/v1/admin/organizations/{id}/owner` | `{"user_id"}` | `204`: that live member becomes Owner. The organization has a live Owner: `409`; a missing or deleted organization, or not a live member: `404` |
| GET | `/api/v1/users/deleted?page=1&per_page=20` | | `{"items": [{"user": User, "deleted_at", "deleted_by"}], "total", "page", "per_page"}`, most recently deleted first |
| POST | `/api/v1/users/{id}/restore` | | `User`. Not deleted: `404`; a live user has the email now: `409` |
| GET | `/api/v1/users/{id}/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "email", "name", "role", "totp_enabled", "disabled"}]}`, oldest first; `change` is `created`, `updated`, `deleted` or `restored`. No versions: `404` |
| GET | `/api/v1/me/tokens` | | `{"items": ApiToken[]}`, newest first: the caller's tokens in use |
| POST | `/api/v1/me/tokens` | `{"name", "expires_in_days": 1..3650 or null}` | `201` and the `ApiToken` plus `"token"`, shown only this once. Only with a session, never with another token: `403` |
| DELETE | `/api/v1/me/tokens/{id}` | | `204`, or `404` for no such token of the caller's |
| GET | `/api/v1/tokens` | | `{"items": ApiToken[]}`: every token in use, for admins |
| DELETE | `/api/v1/tokens/{id}` | | `204`: an admin revokes anyone's token |
| GET | `/api/v1/audit?page=1&per_page=20` | | `{"items": [{"id", "created_at", "created_by", "created_by_email", "token_name", "action", "target", "ip"}], "total", "page", "per_page"}`, newest first. Actions: `login`, `login.failed`, `logout`, `sign_up`, `password.changed`, `password.reset`, `login.sso`, `totp.enabled`, `totp.disabled`, `token.created`, `token.revoked`, `user.created`, `user.updated`, `user.deleted`, `user.restored`, `setup.completed`, `setup.joined`, `link.created`, `link.updated`, `link.deleted`, `link.restored`, `link.imported`, `link.clicks_exported`, `tag.created`, `tag.updated`, `tag.deleted`, `tag.restored`, `organization.created`, `organization.updated`, `organization.deleted`, `organization.restored`, `organization.transferred`, `organization.logo_set`, `organization.logo_removed`, `organization.link_defaults_changed`, `org_token.created`, `org_token.revoked`, `member.joined`, `member.role_changed`, `member.removed`, `member.left`, `member.promoted`, `member.owner_appointed`, `organization.ownerless`, `invitation.created`, `invitation.resent`, `invitation.revoked`, `blocked_host.created`, `blocked_host.deleted`, `blocked_host.restored`, `takedown.created`, `takedown.lifted`, `takedown.restored`. Events are deleted after `AUDIT_RETENTION_DAYS` (default 365) and their `ip` is `null` after `AUDIT_IP_RETENTION_DAYS` (default 90) ([ADR 0028](adr/0028-audit-retention.md)) |

## Workspaces and links

Every link belongs to a workspace: the caller's personal workspace, or an organization they are a member of ([ADR 0011](adr/0011-organizations.md)). A workspace or link in a workspace the caller is not a member of answers `404`, for site admins too. API tokens act as their owner here; an organization token acts in its own organization with its role, and every other workspace is `404` to it.

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| GET | `/api/v1/workspaces` | | `{"items": Workspace[]}`, the personal workspace first, then organizations by name |
| GET | `/api/v1/workspaces/{id}/links?q=&tag=&page=1&per_page=20` | | `{"items": Link[], "total", "page", "per_page"}`, live links newest first; `q` matches the slug, target or title without regard to case; `tag` keeps the links that have the tag of that name, without regard to case (an unknown tag matches none). Every member |
| POST | `/api/v1/workspaces/{id}/links` | `{"target_url", "slug"?, "title"?, "expires_at"?, "disabled"?, "mobile_only"?, "tags"?}` | `201 Link`. `tags` are tag names ([ADR 0017](adr/0017-tags.md)): the ones the workspace does not have yet are created (each is a `tag.created` audit event), names that differ only in case are one tag, and the rules below apply (`422` on `tags` otherwise); a refused link (for example a blocked host) creates no tag. Without a slug, or with an empty one, a 7 character slug is generated. `expires_at` (Unix seconds, or `null` for none) must be in the future: `422` on `expires_at` otherwise; `disabled: true` creates the link switched off ([ADR 0015](adr/0015-link-expiry.md)); `mobile_only: true` makes it redirect phones and tablets only ([ADR 0021](adr/0021-mobile-only-links.md), "Redirects" below). Viewers: `403`; invalid or a slug taken: `422` with `errors`; a target on a blocked host: `422` with the detail "This destination is blocked. Choose another." and `errors.target_url`. More than `LINK_CREATE_PER_HOUR` (default 120) creations by the same user in an hour, by session and API tokens together, or by the same organization token: `429` with `Retry-After`. In an organization, `expires_at` left out takes the default expiry (that many days from now) and `mobile_only` left out the default; a value that is sent, `"expires_at": null` included, is kept. A Member who sends a non-empty slug while the organization keeps slugs to Admins and Owners: `403` ([ADR 0025](adr/0025-link-defaults.md)) |
| GET | `/api/v1/workspaces/{id}/links.csv` | | The workspace's live links as CSV ([ADR 0018](adr/0018-csv-import-export.md)), oldest first, for every member: `text/csv; charset=utf-8`, `Content-Disposition: attachment; filename="links.csv"`, a UTF-8 byte order mark, CRLF line ends. Columns `slug,target_url,title,expires_at,disabled,status,created_at,tags,mobile_only`; `tags` holds the link's tag names, one per line of the cell (a quoted cell with LF between names, by name; empty for none), since tag names cannot hold a line break but may hold commas, semicolons and quotes; `status` is `active`, `expired`, `disabled`, `blocked` or `taken_down`; times are ISO 8601 UTC (`2030-12-31T23:59:59Z`), `expires_at` empty for none, `disabled` and `mobile_only` `true` or `false`. A cell starting with `=`, `+`, `-`, `@`, a tab, a carriage return or `'` gets a `'` in front, so spreadsheets do not run it as a formula |
| POST | `/api/v1/workspaces/{id}/links.csv` | CSV, up to 1 MiB (send `Content-Type: text/csv`) | `201 {"created": 12}`: a link for every row, or none. A header row names the columns in any order, without regard to case: `target_url` (required), `slug`, `title`, `expires_at` (a UTC date `2030-12-31` or date and time, optional `Z` or `+00:00`; must be in the future), `disabled` and `mobile_only` (each `true`, `false`, `yes`, `no`, `1`, `0` or empty; a file without the `mobile_only` column, as exports before it were, makes links that redirect every device), `tags` (names one per line, LF, CRLF or CR between them, blank lines skipped; each follows the tag rules, at most 10 per link, repeats in another case kept once), `status` and `created_at` (both ignored), so an export reads back as it is, tags included. Tags the workspace lacks are created in the same transaction, as `POST .../links` does. A leading `'` before one of the guarded characters is taken off. Every row follows the rules of `POST .../links`, blocked hosts included (the blocked message on `target_url`); slugs must also differ within the file; rows without a slug get a generated one. In an organization an empty `expires_at` or `mobile_only` cell, or a missing column, takes its link default; a Member's row with a slug while the organization keeps slugs to Admins and Owners is a problem of that row on `slug`. Viewers: `403`; more than 1 MiB: `413`; at most 5000 links. Anything wrong: `422` with `detail` and `rows: [{"row", "column", "message"}]` (row 1 is the header; `column` may be `null`; at most 100 listed). The rows count against `LINK_CREATE_PER_HOUR`: a file that does not fit in what is left of the hour is `429`. One `link.imported` audit event (target `workspace:{id}:links:{count}`), then a `tag.created` event per tag the import created, and a `created` version per link |
| GET | `/api/v1/workspaces/{id}/links/deleted?page=1&per_page=20` | | `{"items": Link[], "total", "page", "per_page"}`, most recently deleted first. Admins and owners; others `403` |
| GET | `/api/v1/workspaces/{id}/summary?days=30` | | The dashboard's figures, every member (viewers too), others `404`, a site admin without membership included: `{"workspace_id", "link_base", "links", "from", "to", "range_clicks", "range_bots", "previous_clicks", "previous_bots", "series": [{"day", "clicks", "bots"}], "top_links": [{"id", "slug", "short_url", "title", "clicks"}], "visitors", "countries"}`. The range is the last `days` UTC days (1 to 366, default 30, out of range values are clamped), today included, `from` and `to` as `YYYY-MM-DD`; `previous_*` count the same number of days just before `from`. Clicks are those of every link of the workspace, deleted ones too; `links` counts the live links; `top_links` are the 5 live links with the most clicks in the range, most first, the newest first on a tie, none without clicks. `link_base` is where short links start (`SHORT_URL`, else `PUBLIC_URL`). `visitors` is `null` unless `ANALYTICS_DETAILED=true`, then people's visitors on all its links, each counted once a day (a visitor on two links the same day is one, on two days two), as for one link below; `countries` is `null` unless detailed analytics are on and a GeoIP database is in use, then `[{"name", "clicks"}]`, people's clicks per ISO 3166-1 alpha-2 country, every country, most first. A `days` that is not a number: `400` |
| GET | `/api/v1/links/{id}` | | `Link`; deleted links `404` |
| PATCH | `/api/v1/links/{id}` | any of `{"slug", "target_url", "title", "expires_at", "disabled", "mobile_only", "tags"}` | `Link`. `tags` replaces the link's tags, creating unknown names as when creating; leaving it out or sending `null` keeps them. An empty slug leaves the slug as it is. `expires_at` sets the expiry, or clears it with `null`; a value that differs from the link's current expiry must be in the future (`422` on `expires_at`), and one that equals it is accepted, so an expired link can be edited. `disabled` switches the link off (`true`) or on (`false`). `mobile_only` turns the phone and tablet rule on (`true`) or off (`false`); left out, it stays as it is. Its creator, or an admin or owner; others `403`. A Member who changes the slug while the organization keeps slugs to Admins and Owners: `403` (sending the slug it has is no change). A slug taken: `422`. A blocked target: `422` as on create. Taken down by a site admin: `409`, also when the takedown lands while the request runs (ADR 0016) |
| DELETE | `/api/v1/links/{id}` | | `204`; the link stops redirecting and its slug is free. Same permission as `PATCH`. Taken down: `409` |
| POST | `/api/v1/links/{id}/restore` | | `Link`. Same permission as `PATCH`. Not deleted: `404`; its slug was taken since, or it is taken down: `409` |
| GET | `/api/v1/links/{id}/stats?days=30` | | Click statistics ([ADR 0013](adr/0013-click-statistics.md)), live or deleted link, every member (viewers too), others `404`: `{"link_id", "total", "from", "to", "range_clicks", "range_bots", "series": [{"day", "clicks", "bots"}], "referrers": [{"host", "clicks"}]}`. `total` is all time; the rest covers the last `days` UTC days (1 to 366, default 30, out of range values are clamped), today included, `from` and `to` as `YYYY-MM-DD`. `series` has one entry per day, zero days included; `bots` are the clicks that look like crawlers, link previews or command line clients. `referrers` are the 10 hosts with most clicks in the range, hosts only. A `days` that is not a number: `400` |
| GET | `/api/v1/links/{id}/analytics?from=&to=` | | The analytics page ([ADR 0022](adr/0022-detailed-analytics.md)), live or deleted link, every member (viewers too), others `404`. Everything `stats` answers for the UTC days `from` to `to` (`YYYY-MM-DD`, both included; `to` defaults to today and `from` to 29 days before `to`; at most 366 days; a bad date, a start after the end or a longer range: `422` on `from` or `to`), and `"workspace_id"`, `"slug"`, `"target_url"`, `"deleted"`, `"detail"`. `detail` is `null` unless the installation has `ANALYTICS_DETAILED=true`; then `{"retention_days", "location", "location_pending", "location_attribution", "visitors", "devices": [{"name", "clicks"}], "systems": [...], "browsers": [...], "screens": [{"width", "height", "clicks"}], "countries": [{"name", "clicks"}], "countries_all": [{"name", "clicks"}], "cities": [{"city", "country", "clicks", "lat"?, "lon"?}]}`, each list the 10 values with most clicks by people in the range (bots left out). `visitors` counts each visitor once a day and sums the days of the range: a visitor is a distinct key of the day, made of a secret of that day, the address and the user agent, so the count stays when the address and user agent are blanked after `ANALYTICS_IDENTIFIER_DAYS` (rows kept before keys existed count by their address and user agent per day while they have them); no answer holds an address, a user agent or a key. `devices` are `phone`, `tablet`, `desktop`, `other`. `countries_all` is every country with clicks by people in the range, most first (at most 300), for the map; `countries` is its first 10. In both, `name` is the ISO 3166-1 alpha-2 code in upper case (`"IN"`); a city's `country` is the same code, or `""` when the database gave none. A city's `lat` and `lon` are degrees as numbers rounded to one decimal (about 10 km, `20.3`, `85.8`), present only when the GeoIP record has a position: they belong to the city, never to a click. `location` says whether a GeoIP database is in use now; without one `countries` and `cities` are empty. `location_pending` is `true` while the server downloads its database and has none yet. `location_attribution` names the database the places come from when its licence asks for a credit wherever they show: `"db-ip"` for DB-IP's (a link to `https://db-ip.com`), `"maxmind"` for MaxMind's GeoLite (the line "This product includes GeoLite Data created by MaxMind, available from https://www.maxmind.com"), else `null` |
| GET | `/api/v1/links/{id}/clicks?from=&to=&before=&limit=` | | The single clicks kept in the range, programs too, newest first: `{"items": [{"id", "at", "device", "system", "browser", "referrer_host", "bot", "screen_width", "screen_height", "country", "city"}], "next"}`, never the visitor's address, user agent or position. `limit` is 1 to 200 (default 50); `before` takes the `next` of the page before, and `next` is `null` on the last page. Members only, as above; `404` also while detailed analytics are off |
| GET | `/api/v1/links/{id}/clicks.csv?from=&to=` | | The same clicks as a CSV download (`text/csv`, UTF-8 with a byte order mark, CRLF): `time,device,system,browser,referrer,bot,screen_width,screen_height,country,city`, times in UTC, without address or user agent, the newest 50 000 of the range, formula cells guarded with `'` like the links export. Each export is a `link.clicks_exported` audit event |
| GET | `/api/v1/links/{id}/qr.svg` | | The QR code of the link's short URL (`SHORT_URL`, else `PUBLIC_URL`, then the slug) as `image/svg+xml`, for a live link, every member (viewers too), others `404`. Sent with `Cache-Control: no-store` like every API answer, `X-Content-Type-Options: nosniff` and `Content-Security-Policy: default-src 'none'; sandbox` |
| GET | `/api/v1/links/{id}/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "slug", "target_url", "title", "expires_at", "disabled", "mobile_only", "tags"}]}`, oldest first, live or deleted; `tags` are the names the link had then. Every member |

Rules:

- Slugs: 1 to 64 letters, digits, `-` or `_`, case-sensitive, unique among live links across all workspaces. Names the application uses itself (`dashboard`, `api`, `sign-in` and others, `crates/hywarp-links`) are refused as reserved, without regard to case, and so is the name of a top-level entry of the installation's public folder (`422` on `slug` with the same message, on create, on a changed slug and on each CSV row; ADR 0027). A generated slug never takes one
- Targets: `http://` or `https://`, at most 2048 characters once encoded, no spaces, no user name or password, an ASCII host (an international name in its `xn--` form), and not this service's own host. Other non-ASCII characters are percent-encoded
- Titles: at most 200 characters, may be empty
- Link JSON: besides the fields above, `"tags"` is the array of the names of the link's live tags, in name order (empty for none)

### Tags

Tags label the links of one workspace ([ADR 0017](adr/0017-tags.md)). Names are 1 to 32 characters once trimmed, without control characters, keep the case they were written in and are unique among a workspace's live tags without regard to case; a link has at most 10. Roles are those of the workspace: viewers read, members and up create tags (also by naming new ones on a link), admins and owners rename, delete and restore. A workspace or tag in a workspace the caller is not a member of answers `404`. Every change is an audit event (`tag.created`, `tag.updated`, `tag.deleted`, `tag.restored`) and a version in the tag's history.

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| GET | `/api/v1/workspaces/{id}/tags` | | `{"items": Tag[]}`, live tags by name; every member. A `Tag` is `{"id", "workspace_id", "name", "links", "created_at", "updated_at", "created_by", "updated_by", "deleted_at", "deleted_by"}`, with `links` the number of live links that have it |
| GET | `/api/v1/workspaces/{id}/tags/deleted` | | `{"items": Tag[]}`, most recently deleted first. Admins and owners; others `403` |
| POST | `/api/v1/workspaces/{id}/tags` | `{"name"}` | `201 Tag`. Viewers `403`; an invalid or taken name: `422` on `name` |
| PATCH | `/api/v1/tags/{id}` | `{"name"}` | `Tag`; every link that has it shows the new name. Admins and owners, members and viewers `403`. An invalid or taken name: `422`; a deleted tag: `404` |
| DELETE | `/api/v1/tags/{id}` | | `204`, a soft delete: the links no longer show the tag and `tag=` finds nothing, until a restore. Admins and owners |
| POST | `/api/v1/tags/{id}/restore` | | `Tag`. Admins and owners. Not deleted: `404`; its name was taken since: `409` |
| GET | `/api/v1/tags/{id}/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "name"}]}`, oldest first, live or deleted. Every member |

## Organizations

An organization is a workspace with members ([ADR 0011](adr/0011-organizations.md), [ADR 0012](adr/0012-organization-details.md)). Every route checks the caller's membership and role on the server; a personal workspace, a deleted organization (except where stated) or one the caller is not a member of answers `404`, for site admins too. The site admins' repair of an organization without an Owner is listed under Users. API tokens act as their owner. Organization tokens reach none of these routes: `403`.

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| POST | `/api/v1/organizations` | `{"name", "slug"?}` | `201 Workspace`, the caller its Owner. Without a slug one is made from the name. Invalid or a slug taken: `422` with `errors` on `name` or `slug` |
| GET | `/api/v1/organizations/deleted` | | `{"items": [Workspace & {"deleted_at", "deleted_by"}]}`: deleted organizations the caller is an Owner of, most recently deleted first |
| GET | `/api/v1/organizations/{id}` | | `Workspace`. Every member |
| PATCH | `/api/v1/organizations/{id}` | any of `{"name", "slug", "description"}` | `Workspace`. Admins and owners change the description (one line, at most 280 characters, empty to clear it); only owners the name and the slug, alone or beside a description: others `403`. A slug taken: `422` |
| DELETE | `/api/v1/organizations/{id}` | | `204`, a soft delete: its links stop redirecting, its slug is free, and it leaves every member's workspace list until restored. Owners |
| POST | `/api/v1/organizations/{id}/restore` | | `Workspace`. Owners of the deleted organization; not deleted: `404`; its slug was taken since: `409` |
| GET | `/api/v1/organizations/{id}/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "name", "slug", "description", "logo_hash"}]}`, oldest first; `logo_hash` is the SHA-256 of the logo a version had, never its bytes. Admins and owners |
| PUT | `/api/v1/organizations/{id}/logo` | the bytes of an image, up to 256 KiB | `Workspace`. Admins and owners. The bytes decide what it is: a PNG, JPEG or WebP image is kept, anything else (an SVG, HTML, a larger file) is `422` on `logo`, whatever name or `Content-Type` it came with; more than one byte over the cap is `413` ([ADR 0023](adr/0023-organization-switcher-and-settings.md)) |
| GET | `/api/v1/organizations/{id}/logo` | | The logo, for every member, as `image/png`, `image/jpeg` or `image/webp` with `Content-Security-Policy: default-src 'none'; sandbox` and `Cross-Origin-Resource-Policy: same-origin`. No logo: `404` |
| DELETE | `/api/v1/organizations/{id}/logo` | | `204`. Admins and owners. No logo: `404` |
| POST | `/api/v1/organizations/{id}/transfer` | `{"user_id"}` | `Workspace`, the caller's role now `admin`: that member becomes Owner and the caller Admin, in one write. Owners. The caller themselves: `422` on `user_id`; not a member: `404`; the member left in the meantime: `409` |
| PUT | `/api/v1/organizations/{id}/link-defaults` | `{"expiry_days": 1..3650 or null, "mobile_only", "members_custom_slugs"}` | `Workspace`. Admins and owners; others `403`. An expiry out of range: `422` on `expiry_days`. An `organization.link_defaults_changed` event and a version of the organization ([ADR 0025](adr/0025-link-defaults.md)) |
| GET | `/api/v1/organizations/{id}/tokens` | | `{"items": OrganizationToken[]}`, newest first: the tokens not revoked, expired ones too. An `OrganizationToken` is `{"id", "workspace_id", "name", "role", "prefix", "created_at", "created_by", "last_used_at", "expires_at"}`. Admins and owners |
| POST | `/api/v1/organizations/{id}/tokens` | `{"name", "role": "admin" or "member" or "viewer", "expires_in_days": 1..3650 or null}` | `201` and the `OrganizationToken` plus `"token"`, shown only this once ([ADR 0026](adr/0026-organization-tokens.md)). Admins and owners, from a session only (with a personal token: `403`). `owner` or another role: `422` on `role`; a bad name or expiry: `422`. An `org_token.created` event |
| DELETE | `/api/v1/organizations/{id}/tokens/{token_id}` | | `204`: revoked for good. Admins and owners. Revoked already or another organization's: `404`. An `org_token.revoked` event |
| GET | `/api/v1/organizations/{id}/activity?page=1&per_page=20` | | `{"items": [{"id", "created_at", "created_by", "created_by_email", "token_name", "action", "target", "detail"}], "total", "page", "per_page"}`: what happened in this organization, newest first, never another's and never a client address. `detail` is a few words kept with the event (a member's email, a link's slug, a tag's name, the settings changed), null for events older than this field. `token_name` names the organization token that did it (then `created_by` is its negated ID and `created_by_email` null), null for a person. Actions: the `organization.*`, `member.*`, `invitation.*`, `org_token.*`, `link.*` and `tag.*` actions of the audit log. Events older than `AUDIT_RETENTION_DAYS` (default 365) are gone, here as in the audit log. Admins and owners |
| GET | `/api/v1/organizations/{id}/members?q=&page=1&per_page=20` | | `{"items": Member[], "total", "page", "per_page"}`, by role from Owner down, then by name; `q` matches the name or the email without regard to case. Every member |
| PATCH | `/api/v1/organizations/{id}/members/{user_id}` | `{"role"}` | `Member`. Admins and owners. Only an Owner grants Owner or changes an Owner; the last Owner cannot be demoted: `409` |
| DELETE | `/api/v1/organizations/{id}/members/{user_id}` | | `204`, a soft removal: their links stay with the organization. Admins and owners remove others (only Owners remove an Owner); every member may remove themselves (leave). The last Owner cannot leave: `409` |
| GET | `/api/v1/organizations/{id}/members/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "user_id", "role"}]}`, every membership's versions, oldest first. Admins and owners |
| GET | `/api/v1/organizations/{id}/invitations?page=1&per_page=20` | | `{"items": Invitation[], "total", "page", "per_page"}`, newest first. Admins and owners |
| POST | `/api/v1/organizations/{id}/invitations` | `{"email", "role"}` | `201 Invitation`, valid for 7 days. With SMTP an email carries the link to `/invite?token=...` and `send_status` starts as `pending`; without SMTP the answer carries the link once, in `link`, for the inviter to pass on. Admins and owners, for a role no higher than their own (only Owners invite Owners: `403`). Already a member or invited (and not expired): `409`; invalid: `422`; more than 20 per inviter in 15 minutes, resends included: `429` |
| POST | `/api/v1/organizations/{id}/invitations/{invitation_id}/resend` | | `Invitation`, sent again with a new token and a new 7 days, an expired one too; the link sent before stops working. Without SMTP the new link is in `link`. Admins and owners (an Owner invitation: Owners only). Accepted, revoked or another organization's: `404`; the email joined since, or has a newer pending invitation: `409`; more than 3 times per invitation in 15 minutes, or past the inviter's 20: `429` |
| DELETE | `/api/v1/organizations/{id}/invitations/{invitation_id}` | | `204`; the link stops working. Admins and owners (an Owner invitation: Owners only) |
| POST | `/api/v1/invitations/lookup` | `{"token"}` | `{"organization": {"name", "slug"}, "email", "role", "expires_at", "registered"}` without signing in, so the invite page can offer sign-in (`registered: true`) or sign-up. Used, revoked, expired or unknown: `400` |
| POST | `/api/v1/invitations/accept` | `{"token"}` | `Workspace` of the organization joined. Signed in, with a confirmed email equal to the invited one: otherwise `403` (the invitation stays usable). Used, revoked, expired or unknown: `400`; already a member: `409` |

Rules:

- Organization names: 1 to 100 characters. Slugs: 3 to 40 lower-case letters, digits or `-`, starting and ending with a letter or digit, unique among live workspaces, and not one of the reserved names of link slugs. Sent slugs are lower-cased
- Invitations are single use, bound to the invited email, and stored only as the SHA-256 of their token; with SMTP the token is never shown to the inviter, and without SMTP only in the answer to the write that made it

## Abuse controls (site admins only, `403` otherwise)

Blocked hosts and takedowns ([ADR 0016](adr/0016-abuse-controls.md)). Site admins still see no list of an organization's links: a takedown is made by slug and shows only that link's slug, target and workspace name.

| Method | Path | Body | Answer |
| --- | --- | --- | --- |
| GET | `/api/v1/admin/blocked-hosts` | | `{"items": BlockedHost[]}`, in force, by pattern |
| POST | `/api/v1/admin/blocked-hosts` | `{"pattern", "reason"?}` | `201 BlockedHost`. The pattern is a host name, trimmed and lower-cased, in ASCII (an international name in its `xn--` form), without scheme, port, path, wildcard or trailing dot, not an IP address; it blocks that host and every subdomain at once, for new and changed links and for the redirect. Reason at most 500 characters. Invalid: `422` with `errors`; blocked already: `409` |
| GET | `/api/v1/admin/blocked-hosts/deleted` | | `{"items": BlockedHost[]}`, removed ones, most recently removed first |
| DELETE | `/api/v1/admin/blocked-hosts/{id}` | | `204`, a soft removal: the host is allowed again. None in force: `404` |
| POST | `/api/v1/admin/blocked-hosts/{id}/restore` | | `BlockedHost`, in force again. Not removed: `404`; the pattern is blocked again since: `409` |
| GET | `/api/v1/admin/blocked-hosts/{id}/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "pattern", "reason"}]}`, oldest first; `change` is `created`, `deleted` or `restored`. No versions: `404` |
| GET | `/api/v1/admin/takedowns` | | `{"items": Takedown[]}`, in force, newest first |
| POST | `/api/v1/admin/takedowns` | `{"slug", "reason"}` | `201 Takedown`: the live link with this slug, in any workspace, answers `410` from now on, and cannot be changed, deleted or restored by its workspace. Reason 1 to 500 characters. Invalid, or no live link has the slug: `422` with `errors`; taken down already: `409` |
| GET | `/api/v1/admin/takedowns/lifted` | | `{"items": Takedown[]}`, lifted ones, most recently lifted first |
| DELETE | `/api/v1/admin/takedowns/{id}` | | `204`: lifted, the link redirects again. None in force: `404` |
| POST | `/api/v1/admin/takedowns/{id}/restore` | | `Takedown`, in force again. Not lifted: `404`; the link is taken down again since: `409` |
| GET | `/api/v1/admin/takedowns/{id}/history` | | `{"items": [{"version", "change", "changed_at", "changed_by", "link_id", "slug", "target_url", "reason"}]}`, oldest first; `change` is `created`, `lifted` or `restored`. No versions: `404` |

## Redirects

`GET` or `HEAD` `/{slug}` for a live link in a live workspace answers `302` with `Location: <target_url>` and `Cache-Control: no-store`, so a changed target takes effect at once. A `GET` counts one click for the link, per UTC day, referrer host and bot flag and nothing else: no address, user agent or full referrer is kept. A `HEAD` is not counted. The counting happens after the answer is decided and never changes it; a click that cannot be recorded, or that finds the bounded click queue full during a flood, is counted in `hywarp_clicks_lost_total` (and logged only now and then). A link that has expired or been disabled ([ADR 0015](adr/0015-link-expiry.md)), that a site admin took down, or whose target's host is blocked ([ADR 0016](adr/0016-abuse-controls.md)) answers `410 Gone` instead, for `GET` and `HEAD` and for its preview, with a small fixed HTML page (`text/html`, `Cache-Control: no-store`) that does not name the target; no click is counted and `hywarp_redirects_total` does not move. Its slug stays taken. `GET` or `HEAD` `/{slug}+` is the preview of a link: for a live, active link it answers `200` with a small server-rendered HTML page (no script, no external asset, light or dark by the visitor's setting) that shows the destination URL as text, the link's title and, for a link in an organization, the organization's name (nothing for a personal workspace), all HTML-escaped, and a "Continue to this address" link to the target. It counts no click, `hywarp_redirects_total` does not move, and it is sent with `Cache-Control: no-store`, `Referrer-Policy: no-referrer` and a `Content-Security-Policy` of `default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`. An expired or disabled link answers its `410` page there too. Slugs cannot contain `+`, so only one trailing `+` after a valid, non-reserved slug is a preview; anything else with a `+` is not a link path. A `GET` or `HEAD` of a valid, non-reserved slug (or its preview) with no live link, a deleted one included, answers `404 Not Found` with a small fixed HTML page (`text/html`, `Cache-Control: no-store`, the preview's `Content-Security-Policy`) that says nothing about why, so link checkers and crawlers see that it is not there. Every route of the frontend starts with a reserved name, so none is taken for a slug. On the dashboard host, a `GET` or `HEAD` whose first segment names a top-level entry of the public folder is answered from that folder before any link (ADR 0027, docs/DEPLOYMENT.md): the file with its type, `Cache-Control: public, max-age=300`, an `ETag` (`304` for `If-None-Match`) and its own `Content-Security-Policy`; or a plain `404` with `no-store`. Anything else outside the API (other methods, deeper paths, reserved names) is the frontend, which shows its own not found page for a route it does not know. Before setup there are no links and every such path is the frontend.

With `ANALYTICS_DETAILED=true` ([ADR 0022](adr/0022-detailed-analytics.md)) a counted click also keeps a row with the visitor's address, user agent, device, referrer host, a visitor key of the day and, with a GeoIP database, country, city and the city's position to a tenth of a degree, for `ANALYTICS_RETENTION_DAYS`; the address and user agent are blanked after `ANALYTICS_IDENTIFIER_DAYS` and answered to nobody. A request with `Sec-GPC: 1` or `DNT: 1` keeps no row and gets the `302` (unless `ANALYTICS_HONOUR_GPC=false`); it is counted as above. A `GET` from a web browser (a `User-Agent` that starts with `Mozilla/` and is no crawler, link preview or command line client, with an `Accept` that asks for `text/html`) that `ANALYTICS_SCREEN` allows (by default one whose address the GeoIP database places in a known country outside the EEA, the United Kingdom and Switzerland; `everywhere` or `never`) then answers `200` with a brief HTML page in place of the `302`: `Cache-Control: no-store`, `noindex`, and a `Content-Security-Policy` of `default-src 'none'` that allows the page's one script by its hash and a connection to the same host. The page reports the screen size and replaces itself with the destination at once; without scripts a `<noscript>` refresh goes on, and a link is shown. Every other client and every other browser, and every `HEAD`, gets the `302` as before, and its row has no screen size. The destination then sees the short link host as referrer. The page posts `{"t": token, "w": width, "h": height}` to `POST /api/v1/visits/screen` (any content type, at most 128 bytes, no session or CSRF token): `t` is the page's one-time token, valid for five minutes, and each side is 1 to 16384. A well-formed report answers `204` whether or not its token was good; anything else `400`; more than 60 a minute from one address `429`; `404` while detailed analytics are off. The QR page of a mobile-only link is no click and keeps no row.

A link with `mobile_only` ([ADR 0021](adr/0021-mobile-only-links.md)) redirects phones and tablets as above and answers every other visitor `200` with a small server-rendered HTML page instead, centred in the window: the QR code of the short link as inline SVG (with a text alternative), the short link as selectable text with a Copy button, and a line saying to open it on a phone or tablet. The page never shows the destination or the link's title and has no link to follow. Its one script copies the address the page shows and loads or sends nothing; it shows the Copy button only where the browser has a clipboard, so without scripts the page shows the code and the address alone. No click is counted for it and `hywarp_redirects_total` does not move. The device is read from two request headers: no `User-Agent`, or one of a crawler, link preview fetcher or command line client, is never mobile; otherwise `Sec-CH-UA-Mobile: ?1` is mobile; otherwise the `User-Agent` decides (Android, iPhone, iPad, iPod, or a browser that calls itself mobile or a tablet). `Sec-CH-UA-Mobile: ?0` settles nothing, since Android tablets send it. An iPad in its default mode sends a Mac's `User-Agent` and so gets the QR page. The preview `/{slug}+` follows the same rule: a phone or tablet gets the preview page, everything else the QR page. `HEAD` answers as `GET` does, without a body. Every answer of an active mobile-only link (the redirect, the QR page and the preview) is sent with `Cache-Control: no-store` and `Vary: Sec-CH-UA-Mobile, User-Agent`; the QR page also with `Referrer-Policy: no-referrer` and a `Content-Security-Policy` of `default-src 'none'; script-src 'sha256-...'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`, which allows its one script by its hash. An expired, disabled, taken-down or blocked mobile-only link answers its `410` to every device, and an unknown slug its `404`, before the device is looked at. The flag is a convenience and not an access control: both headers are whatever the client says.

With `SHORT_URL` set ([ADR 0014](adr/0014-short-link-domain.md)) the redirect is also answered on that host, whose `Host` header is matched without regard to case, port or a trailing dot. There only `GET` or `HEAD` of `/healthz`, of a slug and of a slug's preview (`/{slug}+`) answer, and the `POST` of a screen report (`/api/v1/visits/screen`, ADR 0022) (an expired, disabled, taken-down or blocked link answers `410` there too); an unknown slug answers the same `404` page as on the dashboard host, and everything else is `404` problem+json; neither sets a cookie. The dashboard host answers as before, redirects included. A target pointing at either host is refused with `422`.
