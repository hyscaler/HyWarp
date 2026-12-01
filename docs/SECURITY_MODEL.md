# Security model

Security is the first priority (ADR 0005). When it conflicts with convenience, speed or compatibility, security wins.

## Rules for code

- `unsafe_code` is forbidden in every crate
- No `unwrap`, `expect`, `panic`, indexing or string slicing in shipped code (the clippy deny list); a malformed input is an error, never a crash
- SQL is only ever a `&'static str` with bound parameters. sqlx's `query()` only accepts static strings, so string-built SQL does not compile
- Secrets (passwords, database URLs, tokens) never reach logs or error messages; `Secret` has a redacted `Debug`, and `masked()` hides URL passwords
- Every parser of untrusted input has a fuzz target in `fuzz/`
- A new dependency needs `cargo vet` (an audit, an imported one, or an exemption with a reason), and `cargo deny` keeps licenses permissive, sources to crates.io and advisories at zero

## The installation

- The server refuses to run as root
- Umask 077: every file and folder it creates is its user's only. `.env` must be 0600 or the server refuses to start
- `BIND_HOST` defaults to `127.0.0.1`: nothing is reachable from outside until someone decides it should be
- The setup wizard needs a one-time secret printed on the server, so a fresh installation exposed to a network cannot be claimed by whoever finds it first. A wizard that installs on a database another server set up already creates no account and joins it (ADR 0024)
- A SQLite database serves one server, which holds a lock on `<file>.lock` while it runs; several servers share an installation only on PostgreSQL (ADR 0024)

## Accounts and sessions

| Control | Detail |
| --- | --- |
| Passwords | Argon2id (19 MiB, 2 passes), 12 to 256 characters, checked off the async runtime. Unknown emails are checked against a dummy hash, so timing does not reveal which accounts exist |
| Sessions | 32 random bytes in an `HttpOnly`, `SameSite=Lax` cookie, `Secure` over HTTPS; the database keeps only its SHA-256. Sliding expiry (`SESSION_TTL_HOURS`, default a week), and never longer than `SESSION_MAX_DAYS` from sign-in (default 30 days) |
| CSRF | A separate 32-byte token per session, returned at sign-in and required in `X-CSRF-Token` on every unsafe method, compared in constant time |
| Rate limits | Per 15 minutes: 20 failed logins per address, 5 per account, 5 wrong TOTP codes per pending login, 5 wrong setup secrets per address. Every limit on a guess or on mail sent (logins, the CAPTCHA they trigger, TOTP codes, sign-ups, password resets, invitations) is counted in the database, so attempts spread over several servers add up (ADR 0024); its keys are stored as their SHA-256, and a check that cannot read the database refuses the request. The setup secret, link creation and screen reports are counted per server |
| Short domain | With `SHORT_URL` set, the short host answers only slug redirects and `/healthz` (everything else `404`, no cookies), and targets may not point at it or at the application (ADR 0014) |
| Link creation | At most `LINK_CREATE_PER_HOUR` (default 120) links per user per hour, by session and API tokens together, against spam from self sign-ups; every row of a CSV import counts |
| CSV import and export | ADR 0018. The import is parsed by our own RFC 4180 reader (fuzzed), capped at 1 MiB and 5000 rows, checks every row by the create path's rules (blocked hosts included), and creates all or nothing in one transaction; its errors name rows and columns and never echo the file. The export puts `'` before any cell a spreadsheet would run as a formula (`=`, `+`, `-`, `@`, tab, carriage return) |
| Abuse controls | Site admins block target hosts (with every subdomain) and take down single links by slug (ADR 0016). A blocked target is refused on create and update; a blocked or taken-down link answers `410` on every host, never showing its target. The blocklist is held in memory and reloaded after each change, so redirects do not query it; with several servers, each compares its copy's version with the database's at most every 5 seconds, so a change reaches every server within 5 seconds (ADR 0024). A takedown shows the admin only that link's slug, target and workspace name; its owners see the reason and cannot change, delete or restore the link until an admin lifts it |
| Mobile-only links | A link with `mobile_only` redirects phones and tablets and shows every other visitor the QR code of its short address, never the destination or the title (ADR 0021). The device is a guess from `Sec-CH-UA-Mobile` and `User-Agent`, which the client chooses: it keeps desktop visitors, crawlers and link preview fetchers from the destination, and is not an access control. A missing or unrecognised agent and every bot get the QR page. The classifier is pure and fuzzed; nothing of either header is stored. Answers that depend on the device carry `Vary` on both headers and `no-store`. An expired, disabled, taken-down or blocked link answers `410` before the device is looked at. The QR page's one script, which copies the short address it reads from the page, is allowed by its hash alone |
| Sign-up | Every attempt counts: 5 per address per 15 minutes. New accounts are members. Without SMTP a taken email answers `409`, which tells the address is registered; with SMTP every sign-up answers `202` alike and the account confirms its email before signing in, unless it carries an invitation for that email (the link proved the address) |
| CAPTCHA | Off unless `CAPTCHA_PROVIDER`, `CAPTCHA_SITE_KEY` and `CAPTCHA_SECRET_KEY` are set (ADR 0020): Cloudflare Turnstile, hCaptcha or Google reCAPTCHA v2. Sign-up and password reset requests always need a token; a sign-in needs one after 3 failures of its address or account in 15 minutes. The server checks the token with the provider before any lookup by email, password hash or email, and refuses with `422`; when the provider cannot be asked it refuses with `503` (fail closed). API tokens and redirects are never challenged. The secret key is never logged, shown or sent to the browser |
| Organizations | Every organization route checks live membership and role on the server; non-members, site admins included, get `404` (ADR 0011, ADR 0012). The one site admin action makes an existing member Owner of an organization that has none, refuses while it has one, and shows no links. Only Owners grant Owner or touch an Owner, and the last Owner stays; a transfer of ownership is one write. The workspace chosen in the dashboard is kept in the browser and grants nothing (ADR 0023) |
| Organization logos | Uploaded bytes are untrusted (ADR 0023). A logo is kept only when its bytes start as a PNG, JPEG or WebP image; the name and `Content-Type` it came with are never read, an SVG is refused, and the cap is 256 KiB. The server never decodes it. It is stored in the database and served to members only, as one of three fixed image types with `nosniff`, `Content-Security-Policy: default-src 'none'; sandbox` and `Cross-Origin-Resource-Policy: same-origin`. The type check has a fuzz target |
| Organization activity | Owners and Admins read their own organization's events: each audit event carries the workspace its handler checked, and the route reads by that ID only. It never returns client addresses; those stay with site admins |
| Invitations | 32 random bytes, stored as their SHA-256; single use, a week long, bound to the invited email, which the accepting account must have confirmed. With SMTP the link goes by email only and is never shown to the inviter; without SMTP the inviter gets it once, to pass on (ADR 0023). 20 per inviter per 15 minutes. Sending one again makes a new token, ends the old link, counts against those 20, and is refused after 3 times per invitation in 15 minutes |
| Email links | Password resets (an hour) and email confirmations (two days) carry 32 random bytes, stored as their SHA-256 and used once. Asking for a reset answers `202` either way and sends in the background, so neither the answer nor its timing tells whether an email has an account. A reset ends every session |
| Audit log | Sign-ins (failed ones too), sign-outs, password and two-factor changes, account changes and setup are recorded with who, what and the address; events are never changed or deleted. A failed write is logged and does not undo the action |
| API tokens | 32 random bytes after a `hywarp_` prefix, shown once; only the SHA-256 is stored. A token acts as its owner and follows the two-factor policy; it cannot make more tokens. Revoking keeps the row with who and when; optional expiry up to ten years |
| Organization tokens | ADR 0026. `hywarp-org_` and 32 random bytes, shown once; only the SHA-256 is stored, in a table apart from personal tokens. Made, listed and revoked by an organization's Owners and Admins from a session, never with a token; revoking is for good. A token acts only in its organization, with the role it was made with (Admin, Member or Viewer, never Owner), on its links, tags and statistics; every other route (account, session, workspace list, organization settings, members, invitations, tokens, site admin) answers `403`, and other workspaces `404`. It stops while its organization is deleted. Its actions are recorded under its name, never a person's, and count against `LINK_CREATE_PER_HOUR` on their own |
| Link defaults | ADR 0025. Applied by the server when a field is left out; whether a Member may choose a slug is checked by the server on create, change and CSV import, whatever the browser shows |
| Metrics | Off unless `METRICS_TOKEN` (32 characters or more) is set; the token is compared in constant time. Labels hold route patterns, never paths, IDs or user data |
| Click statistics | A redirect counts one click per link, UTC day, referrer host and bot flag (ADR 0013). Unless detailed analytics are turned on (next row), no address, user agent, full referrer, cookie or visitor identifier is stored; the host is validated, lower-cased and capped, 25 hosts per link and day. Counting runs after the redirect is decided and cannot change it. Statistics are readable by members of the link's workspace only |
| Detailed analytics | Off unless `ANALYTICS_DETAILED=true` (ADR 0022). Then each click also keeps a row: the full IP address, the user agent (512 characters at most), device, system and browser read from it, referrer host, bot flag, screen size, and country, city and the city's position rounded to a tenth of a degree when a GeoIP database is in use. These are personal data. Rows are deleted for good after `ANALYTICS_RETENTION_DAYS` (default 90) by the hourly sweep, at most 10 000 are kept per link and day, and they are written after the answer, on the click queue. Only members of the link's workspace read them; a site admin without membership gets `404`. **No route, page or export answers an address or a user agent to anyone**, whatever their role: they are stored to count visitors by, and only the installation's operator can read them, in the database. Tests read every answer as text for each role to hold that. `hywarp admin erase-visitor --address <ip>` deletes one visitor's rows on request; its audit event records the count, not the address. Addresses, user agents and tokens are never logged, and each CSV export is an audit event. No cookie or identifier is put in the visitor's browser |
| Brief page | With detailed analytics on, a browser gets a small page in place of the `302`, which reports the screen size and goes on. The destination is written only as escaped HTML, never into script; the one script is a constant allowed by its hash (`default-src 'none'; script-src 'sha256-...'; connect-src 'self'`), and only `http` and `https` destinations get a page. Programs, crawlers and link previews keep the `302` |
| Public pages | ADR 0027. Files of `PUBLIC_DIR` (`public` by default) are served read-only on the dashboard host, never on the short host or in setup mode. The application's own paths come first; a slug that a top-level entry has is refused as reserved, and a link hidden by an entry added later is logged. A path is never decoded: each segment is 1 to 255 of `A-Z a-z 0-9 . - _`, not starting or ending with a dot and no Windows device name, at most 16 segments and 1024 bytes, so no `..`, dotfile, separator, drive, stream, short name, escape or NUL reaches the file system (a pure check with a fuzz target). Every step must be a plain folder and the last a regular file, read without following links: symbolic links and junctions are refused at any depth, and the resolved file must lie in the resolved folder by whole components. No listings, at most 8 MiB a file, types from a fixed table and everything else a download, `nosniff`. The pages share the dashboard's origin, so their Content Security Policy runs no script (`script-src 'none'`, no forms, frames, plugins or `<base>`); `PUBLIC_SCRIPTS=true` allows script files of this origin, never inline ones. Only the operator writes the folder |
| Screen report | `POST /api/v1/visits/screen` needs the 16-byte random token of one brief page (its SHA-256 is stored), valid once for 5 minutes, and two numbers from 1 to 16384. It changes nothing but that row, so it takes no session and no CSRF token. 60 per address per minute; the answer is `204` for any well-formed report, so it tells nothing about tokens |
| Single sign-on | OpenID Connect authorization code flow with PKCE (S256), a random state (single use, ten minutes, stored as its SHA-256 so any server can finish the sign-in, ADR 0024) and nonce. The ID token comes straight from the token endpoint over verified TLS, so its claims are checked (issuer, audience, expiry, nonce) and its signature is not (ADR 0010). The issuer and its endpoints must be HTTPS. Accounts match by verified email only; new ones only with `OIDC_CREATE_USERS`. TOTP still applies. Failures redirect with a code, never details |
| Two-factor policy | `TOTP_POLICY` in `hywarp-http` (optional, admins or everyone), set when the project is made. A user it covers cannot turn TOTP off, and until it is on reaches only the session, sign-out and TOTP setup |
| TOTP | RFC 6238, SHA-1, 6 digits, 30 seconds, one step of drift; a code is never accepted twice. A password-checked login waits at most 5 minutes for its code |
| Changes | Changing a password ends every other session; disabling a user ends all of theirs; admins cannot demote, disable or delete themselves, so at least one admin always remains |
| Recovery | `hywarp admin reset-password` on the server, which needs shell access as the installation's user |

## HTTP

- Security headers on every response: a strict Content Security Policy (`script-src 'self'`, no inline scripts; `frame-ancestors 'none'`; with a CAPTCHA on, that one provider's script, frame, style and connect sources and nothing else, ADR 0020; no script at all on the operator's public pages, ADR 0027), `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: strict-origin-when-cross-origin`, a restrictive `Permissions-Policy`, `Cross-Origin-Opener-Policy: same-origin`, and HSTS when the public URL is HTTPS. A handler may set only a stricter Content Security Policy or Referrer Policy of its own (the QR code, the link preview, the QR page of a mobile-only link, the public pages); the other headers, and `no-store` on the API, are always forced
- API responses are `Cache-Control: no-store`
- Request bodies are limited to 64 KiB, except a CSV link import (1 MiB, that route only) and an organization logo (256 KiB and one byte, that route only)
- `X-Forwarded-For` is trusted only with `BEHIND_PROXY=true`
- Errors never include internal detail; a `500` is logged on the server and answered generically

## What leaves the installation

Nothing, unless an operator turns one of these on: email through the configured SMTP server, single sign-on with the configured provider, a CAPTCHA, and detailed analytics, which download a GeoIP database.

Detailed analytics (ADR 0022) send nothing about visitors out. The visitor's browser reports its screen size to the same host that served the brief page, and country and city come from a database file on the server, read in memory: no address is sent to a location service. What changes is what stays in: addresses and user agents in the installation's own database, until their retention ends.

With detailed analytics on and no `GEOIP_DATABASE` of the administrator's, the server downloads DB-IP's free IP to City Lite database:

- **From the server to DB-IP**: an HTTPS `GET` of `https://download.db-ip.com/free/dbip-city-lite-YYYY-MM.mmdb.gz` with `User-Agent: HyWarp/<version>`, once a month when a new file is out, plus a request a day while this month's file is not published, and retries after a failure (an hour, then doubling, at most a day apart). DB-IP sees the server's address and when it asks; nothing about links or visitors is sent
- **Bounds**: no redirect is followed, the answer is capped at 256 MB compressed and 512 MB decompressed, and a download may take 15 minutes. The file is written to a temporary file in `data/geoip/` (mode `0700`, files `0600`), opened as an MMDB database of DB-IP's city type with at least 100 000 nodes, and only then renamed over the previous month's. A failed, oversized or corrupt download is logged and leaves the database in use as it was
- **Off**: `GEOIP_DOWNLOAD=false` for an installation that must make no outbound calls; then no location is kept unless `GEOIP_DATABASE` names a file

With a CAPTCHA on (ADR 0020):

- **From the visitor's browser to the provider**: the sign-up and forgot-password pages, and the sign-in page after failed attempts, load the provider's script and widget. The provider sees the browser's address and whatever its widget collects to tell people from bots, and may set cookies of its own. No other page loads it
- **From the server to the provider**: the secret key and the token, over HTTPS, once per checked form. With `CAPTCHA_SEND_CLIENT_IP=true` also the visitor's address as the server saw it; off by default
- **Never**: the email, name or password on the form, or anything about links
- An installation with a privacy notice should name its provider there. Each provider publishes what it collects and how long it keeps it

## Supply chain

Every change passes, before it is pushed: rustfmt, clippy with the deny list, the SPDX check, `cargo deny`, `cargo audit`, `cargo vet`, gitleaks over the whole history, `npm audit` for production dependencies, 100% coverage, mutation testing of changed code, and the fuzz targets. Release archives carry an SBOM and checksums.

CI runs the same gates again on every `test-*` and `vX.Y.Z` tag.

Accepted advisories are listed with their reason in `deny.toml` (and mirrored in `.cargo/audit.toml`) and removed as soon as a fix can be used.

## Reporting

See [SECURITY.md](../SECURITY.md).
