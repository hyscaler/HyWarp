# History

Dated log of decisions and milestones, newest first. Link ADRs where they exist.

## 2026-12-01: MaxMind GeoLite2 City with a license key

- The owner asked whether a MaxMind license key could make the server download MaxMind's database itself ([ADR 0022](docs/adr/0022-detailed-analytics.md), amendment). `MAXMIND_ACCOUNT_ID` and `MAXMIND_LICENSE_KEY` (both or neither, the key a secret) make the background download fetch GeoLite2 City in place of DB-IP Lite; without them nothing changed
- Each daily look asks for the archive's SHA-256 and fetches the archive only when it changed; the outbound client follows one redirect, to MaxMind's storage host exactly, without the credentials. Only `GeoLite2-City.mmdb` is taken from the `.tar.gz`, by a small tar reader with its own fuzz target (`geoip_archive`); no new crate
- What the GeoLite licence asks: the attribution line on the analytics page whenever a GeoLite database is loaded, and old copies gone within 30 days of a newer release, so a file built more than 30 days ago is deleted. Each operator accepts the licence when creating the account
- Tested against local stand-ins for MaxMind and its storage; the live download is untested

## 2026-12-01: Privacy safeguards for detailed analytics in Europe

- The owner wants hywarp.com to keep detailed analytics within the GDPR and the ePrivacy Directive, with a privacy policy that describes exactly what the server does ([ADR 0022](docs/adr/0022-detailed-analytics.md), amendment; [ADR 0028](docs/adr/0028-audit-retention.md))
- Reading the screen size runs a script on the visitor's device, which needs consent in Europe. `ANALYTICS_SCREEN=outside-europe` (default) shows the brief page only to browsers that the GeoIP database in memory places in a known country outside the EU, the EEA, the UK and Switzerland (one constant with a test, with the territories GeoIP databases name apart); an unknown place counts as Europe. `everywhere` is for operators with a consent basis of their own, `never` turns the page off. The lookup decodes the country alone: 0.76 microseconds on average, 1.9 at the 99th percentile, on DB-IP's 127 MB city database
- `Sec-GPC: 1` and `DNT: 1` count the click and keep no row and no page, for every client (`ANALYTICS_HONOUR_GPC`, default on)
- A click row's address and user agent are blanked after `ANALYTICS_IDENTIFIER_DAYS` (default 30, at most the retention); the row stays for `ANALYTICS_RETENTION_DAYS`. Unique visitors are now counted once a day, by a key made of a random secret of the day, the address and the user agent (migration 0019, `visitor_salts` shared by every server); the secret is deleted once the next day is over. Visitors of a range are visitor-days, as Plausible counts them, and no count changes when the identifiers go. Rows from before the migration count by address and user agent per day
- `erase-visitor` finds only rows that still have an address; older ones hold nothing that ties them to a person, and DEPLOYMENT.md says how to answer such a request
- Audit events are deleted after `AUDIT_RETENTION_DAYS` (default 365, 30 to 3650) and lose their address after `AUDIT_IP_RETENTION_DAYS` (default 90), in the hourly sweep; organization activity loses old events too
- `hywarp config check` prints the effective privacy settings in one block; docs/DEPLOYMENT.md has "Running it under the GDPR" with what an operator still has to do

## 2026-12-01: The home page shows this server's own addresses

- The owner asked for the home page's `go.example.com` to come from `.env`, cached. `GET /api/v1/site` now also answers `public_url` and `short_url` (the short-link origin, `PUBLIC_URL` when `SHORT_URL` is unset) with `Cache-Control: public, max-age=300`; in setup mode all fields are `null` and it is `no-store`
- The home page's API example uses `public_url` (the API lives on the dashboard host, ADR 0014), the sample link of the home page and sign-in panel uses the short-link host; the page's own address stands in while the answer loads, fails or is empty. The drawn QR code is still a picture

## 2026-12-01: The installation's own pages

- The owner asked for custom HTML pages and folders in a public folder, so hywarp.com can publish a privacy policy before detailed analytics are turned on there ([ADR 0027](docs/adr/0027-public-pages.md))
- `PUBLIC_DIR` (default `public`, empty turns it off) is served read-only on the dashboard host, read at each request; its top-level entries are kept in memory and read again every 5 seconds. The application's own paths win, then the folder, then short links. `about`, `docs`, `help`, `privacy`, `static` and `terms` stay reserved for slugs and are left to pages
- A slug that a top-level entry has is refused as reserved on every path that chooses one, generated slugs skip them, and a link hidden by an entry added later is logged at start and when the folder changes
- Names are a fixed alphabet with no leading or trailing dot, never decoded (the `public_paths` fuzz target); links and junctions are refused at every step and the resolved file must lie in the folder; 8 MiB a file; types from a fixed table, everything else a download
- The pages run no script by default (`script-src 'none'`, no forms, frames or plugins); `PUBLIC_SCRIPTS=true` allows script files of this origin. `Cache-Control: public, max-age=300` and an ETag from size and modification time
- `PRIVACY_URL` and `GET /api/v1/site`: a Privacy link in the home page's footer, the dashboard's sidebar, under the sign-up form and on the brief page

## 2026-12-01: Several servers on one PostgreSQL database

- [ADR 0024](docs/adr/0024-several-instances.md) amends ADR 0002, 0010 and 0016: several servers, each in its own folder, can serve one installation on one PostgreSQL database behind a load balancer. SQLite stays one server, and a second server on the same file stops with a message
- Migration 0015 moves what every server must see into the database: single sign-ons under way (under the state's SHA-256, used once even when two callbacks race), the rate limits on guesses and mail (logins and the CAPTCHA they trigger, TOTP codes, sign-ups, password resets, invitations; keys as SHA-256, same sliding window as before), and a version of the blocked hosts that each server checks every 5 seconds, so a change reaches every server within 5 seconds and the redirect stays one query
- The setup secret, link creation and screen reports keep per-server limits; metrics, the click queue and the hourly sweep run on every server, which is safe as it is
- Migrations already ran under sqlx's advisory lock; the first admin is now created under a lock of its own, and a second wizard on a database set up already joins it without making an account (`"joined": true`, audit event `setup.joined`)
- docs/DEPLOYMENT.md has a "Several instances" section with an nginx upstream

## 2026-12-01: No visitor addresses for anyone, and DB-IP downloaded at run time

- The owner decided users must not be able to dump visitors' addresses, only analytics on location and the like ([ADR 0022](docs/adr/0022-detailed-analytics.md), amendment). The clicks list and its CSV export no longer hold the address or the user agent, for any role, site admins included; tests read each answer as text for every role. Both are still stored, to count unique visitors, and deleted by retention
- Rows still show exact times and cities: on a small link the breakdowns single out as much, so no minimum per city was applied
- `hywarp admin erase-visitor --address <ip>` deletes one visitor's click rows on request, in both forms an IPv4 address is stored in, and audits the count without the address
- With detailed analytics on and no `GEOIP_DATABASE`, the server downloads DB-IP's IP to City Lite database into `data/geoip/` in the background, looks daily for a new month and replaces the file atomically; a failed download keeps the old one. `GEOIP_DOWNLOAD=false` turns it off. A file named in `GEOIP_DATABASE` still stops the start when it cannot be read; a downloaded one is only logged. The page credits DB-IP (CC BY 4.0)
- Click rows keep the city's position in tenths of a degree (migration 0018), the city breakdown answers `lat` and `lon` for the map, and `countries_all` gives the map every country with clicks while `countries` stays the top 10

## 2026-12-01: Design pass on the signed-in pages

- The dashboard shows the selected workspace: clicks over 7, 30 or 90 days against the days before, live links, people, bots and visitors, the most clicked and newest links, people's clicks per country on a map, and recent activity for Owners and Admins; a new workspace says what to do first. `GET /api/v1/workspaces/{id}/summary` answers it, for members only
- Every list page shares one pattern (ADR 0007 amendment), the link wizard has a live preview beside its steps, and the analytics page lays out its figures, a zoomable world map (ADR 0022 amendment; Natural Earth shapes, d3-geo, d3-zoom, topojson-client), the chart and the breakdowns as a grid
- The QR page of a mobile-only link is centred and copies its address (ADR 0021 amendment)

## 2026-12-01: Link defaults and organization tokens

- Organizations have link defaults ([ADR 0025](docs/adr/0025-link-defaults.md), migration 0016): a default expiry in days, mobile-only on or off, and whether Members choose slugs. A field left out of a create or an empty CSV cell takes the default; a Member's slug is refused with `403` (a row problem in an import) when slugs are kept to Admins and Owners
- Organizations have API tokens of their own ([ADR 0026](docs/adr/0026-organization-tokens.md), migration 0017): `hywarp-org_` tokens with an Admin, Member or Viewer role, only on the organization's links, tags and statistics, `403` everywhere else. They outlive the person who made them, stop while the organization is deleted, and are recorded as the creator of their links by their negated ID and in the activity by their name
- The organization settings gain Link defaults and API tokens tabs, and the link wizard starts from the defaults

## 2026-12-01: Start at boot without root

- `install-cron.sh` in the Linux archive adds an `@reboot` line for the installation folder to its owner's crontab and starts the server, for servers where root is not at hand for `install-systemd.sh`. It keeps the other lines of the crontab, can be run again safely, and `--uninstall` removes the line
- The code of conduct names `conduct@hywarp.com`

## 2026-11-30: Detailed analytics, as an opt-in

- [ADR 0022](docs/adr/0022-detailed-analytics.md) amends [ADR 0013](docs/adr/0013-click-statistics.md): with `ANALYTICS_DETAILED=true` each click keeps a row (address, user agent, device, system, browser, referrer host, screen size, and country and city from an optional MMDB file), deleted after `ANALYTICS_RETENTION_DAYS` (90). Off by default, and then nothing changed
- A browser gets a brief page in place of the `302` that reports its screen size with a one-time token and goes on at once; programs, crawlers and link previews keep the `302`. The destination is only ever escaped HTML, and the page's one script is a constant allowed by its hash
- Rows are written on the click queue, at most 10 000 per link and day. A visitor is a distinct pair of address and user agent. The QR page of a mobile-only link keeps no row
- `maxminddb` reads the GeoIP file into memory at start; a file that cannot be read stops the start
- The statistics dialog became the page `/links/{id}/analytics`, with a date range, breakdowns, the single clicks and a CSV export, for members of the link's workspace only

## 2026-11-30: The workspace switcher and organization settings

- A switcher at the top of the sidebar chooses the workspace the whole dashboard shows, kept per user in the browser; the Organizations list became the Organization page, with General, Members, Invitations, Activity and Danger zone tabs ([ADR 0023](docs/adr/0023-organization-switcher-and-settings.md))
- Organizations have a description and a logo: PNG, JPEG or WebP by their bytes, 256 KiB at most, stored in the database, served to members only; new `logo` fuzz target
- Invitations can be sent again (new token, new week, 3 times per invitation in 15 minutes), show how the last send went, and without SMTP hand the link to the inviter, which amends ADR 0012
- Members and invitations come in pages, members can be searched, and ownership is transferred in one write
- Audit events carry their workspace and a few words of detail (migration 0014, with a backfill), so Owners and Admins read their organization's own activity, without client addresses
- The link wizard creates in the switcher's workspace; a link to another workspace switches to it

## 2026-11-30: A new home page, split sign-in pages and a mark

- The home page at `/` is full width: a dark stone first screen with a short link, its click chart and its QR code drawn in code (a sample on `example.com` names, labelled as one), what a link can do, organizations with a table of the four roles, an example API call, and the two ways in side by side: an account on this server, or hosting HyWarp yourself (GitHub and hywarp.com). It reads the same on every installation and claims only what the product does
- Every signed-out page (sign-in, sign-up, forgot and reset password, the two-factor code, invitations, email confirmation) shares one layout: the brand panel beside the form from 1024 px, a short brand bar above the form below that, and a theme switch. The forms and their API calls are unchanged; their cards lose the frame inside the layout
- The mark is an H whose crossbar bends from one stem to the other, on a bronze tile, in `frontend/src/assets/logo.tsx` alone; the favicons carry the same shapes. It is a proposal for the owner to approve or replace
- The dark panels take the dark palette through the `dark` class, so no colour token was added ([ADR 0007](docs/adr/0007-frontend.md), amended). On screens 2200 px wide and more both pages are shown a quarter larger
- Looked at in headless Chrome at 360, 390, 768, 1024, 1440 and 2560 px in both themes, with the API answers stubbed: no sideways scroll and no console errors. Not yet checked in other browsers, with a real CAPTCHA widget, or with a screen reader

## 2026-11-30: Mobile-only links, and new links in a wizard

- [ADR 0021](docs/adr/0021-mobile-only-links.md): a link can be mobile only. Phones and tablets are redirected as before; everything else gets a page with the QR code of the short address, the address and one line, and never the destination or the title
- The device is read on the server from `Sec-CH-UA-Mobile` and `User-Agent` by `hywarp_links::is_mobile` (table tests, the `devices` fuzz target). No agent and every bot count as not mobile, so link preview fetchers get the QR page; `?0` in the hint settles nothing, because Android tablets send it. An iPad in its default mode calls itself a Mac and sees the QR page
- A QR page view counts no click. Expired, disabled, taken-down and blocked links answer `410` first. The preview `/{slug}+` follows the same rule, so it cannot be used to read the destination from a desktop. Answers of a mobile-only link carry `Vary: Sec-CH-UA-Mobile, User-Agent` besides `no-store`
- `mobile_only` is in migration 0012, the history, the API, and the last column of the CSV export and import; files without the column import as before
- Creating and editing a link moved from a dialog to full pages in three steps: destination and slug, options, review. Each step checks its own fields, a refusal by the server opens the step that asks for the field, the browser's back button moves between steps, and creating ends on a page with the short link, a copy button and its QR code. The dialog is gone

## 2026-11-30: Mutation testing passes over the whole codebase

- With no earlier release to compare with, CI mutates everything, and that run left 47 mutants missed and 14 timed out, in code written before CI ran. Each now has a test that fails for it: the open redirect check after single sign-on (`//host`, absolute URLs and backslashes land on the dashboard), the sweep and the exact expiry of unfinished sign-ins, the discovery document's issuer and endpoint schemes one by one, the lifetime of reset and confirmation links to the second, the session cookie after a TOTP code, the hourly session refresh, the 64 KiB body limit, page offsets, gzip only for clients that take it, histogram buckets, the folder of a SQLite file, `.env` quoting, the lock wait, log rotation at 10 MiB, the server's process group, the two-second wait for a busy address and the hourly session sweep. None of them showed a fault in the code
- Four are left out, each with its reason in `coverage-exclusions.md`: the service's Windows code, now in `windows.rs` (mutation testing runs on Linux; the Windows test run holds it), and three mutants that change nothing: `Argon2::default()` has the very cost `argon2()` sets, `19 / 1024` falls back to it, and the early return in `totp::verify` only saves work
- No test waits without a limit any more, so a mutant that would hang the tests fails one instead: service tests give a server 20 seconds to come up and 10 to stop, a followed log and an in-process command run on a thread the test stops waiting for, and the floor of the timeout is two minutes
- `.env` is written by one function on every system (it differed on Windows only by not syncing the file)
- CI builds the fuzz targets once and runs each for its minute in a job of its own, instead of one after another
## 2026-11-30: Optional CAPTCHA on the public forms

- [ADR 0020](docs/adr/0020-captcha.md): Cloudflare Turnstile, hCaptcha or Google reCAPTCHA, off unless `CAPTCHA_PROVIDER`, `CAPTCHA_SITE_KEY` and `CAPTCHA_SECRET_KEY` are set. Rate limits count per address, and a bot spread over many addresses could still sign up in bulk
- Sign-up (with an invitation too) and password reset requests always need a token; a sign-in needs one after 3 failures of its address or account in 15 minutes, counted by the limiter that was there. API tokens and redirects are never challenged
- reCAPTCHA is v2, the checkbox: pass or fail like the other two, with a challenge a doubted person can solve, and no score threshold to tune
- The server checks the token before any lookup by email, password hash or email, and fails closed: a provider that cannot be asked means `503`, not an open form
- The call goes through the HTTP client single sign-on already used, now shared in `outbound.rs`; no new dependency. It is the one opt-in exception to ADR 0002's rule of no run-time dependency but the database
- The Content Security Policy is unchanged without a CAPTCHA and opens for the one chosen provider with it
- Found by the tests on the way: serde reads a struct from a JSON array, so `[true]` would have counted as a pass (a verdict must now be an object), and a provider that echoed our secret key in an error code would have put it in the log (only codes from our own list are logged)

## 2026-11-30: Archives for Linux, macOS and Windows

- Releases have five archives: Linux x86_64 and ARM64 (static, cross-built with cargo-zigbuild), macOS x86_64 and ARM64 (built on a macOS runner, macOS 11 or later), and a Windows x86_64 zip with `hywarp.exe` (MSVC). Paths are remapped out of every binary and Windows links with `/Brepro`; the zip is written by Python with fixed times and order, so it is reproducible like the tarballs
- Start at boot on each system ([ADR 0019](docs/adr/0019-start-at-boot.md)): the systemd unit, now named `hywarp.service` as its install script expects (it had kept the template's name, so the install failed), a launchd daemon with `install-launchd.sh`, and a scheduled task with `install-task.ps1`, which also limits the folder's access list. All three run `hywarp start` in the foreground, restart it only after a failure, and take `--uninstall` (`-Uninstall`)
- CI runs the tests and clippy on macOS and Windows too, and smoke-tests an archive on each system with `--boot`, which installs the start at boot, checks the server it starts, stops it with `hywarp service stop` and removes it. The release waits for all of them and uses written notes (`docs/releases/0.1.0.md`)
- Windows fixes found by those runs: SQLite files are opened by a `sqlite:<path>` URL, since sqlx's `Any` driver read the `C:` of `sqlite://C:\...` as a host and port; the binary drops the `\\?\` prefix `canonicalize` puts on its own path, which made joined paths such as `data/hywarp.db` unusable; tests capture command output in files, because on Windows the server inherits the handles of the command that starts it
- CI fixes from the first runs: the toolchain is pinned to Rust 1.99.1 (`rust-toolchain.toml`), since Rust 1.100 counts the log macros' arguments at their call sites and the coverage gate then fails on code no test can reach through both of the macro's branches; coverage and mutation testing get the frontend build, without which the asset code goes untested; mutation testing runs on SQLite in 24 shards, and leaves out `tty.rs` as coverage does; a test finds the built binary whichever folder layout cargo uses
- The macOS and Windows binaries are unsigned: DEPLOYMENT.md and the archive's README.txt say what Gatekeeper and SmartScreen show and how to get past them

## 2026-11-29: Contrast colours, status icons, touch targets

- The owner approved the proposed palette changes ([ADR 0007](docs/adr/0007-frontend.md), amendment of 2026-11-29): control borders reach 3:1 (light 3.12:1, dark 3.14:1), the light focus ring 3.44:1 on a highlighted menu item, light muted text 4.66:1 on the muted surface. Control fills keep their old tint through a new `--input-fill` token
- Link statuses show an icon beside the label (a clock for Expired, a pause for Disabled, and one each for the others), so Expired and Disabled no longer differ by text alone
- Buttons are at least 44 px tall (icon buttons 44 px wide) on touch screens, set once in the shared button component; they stay 36 px with a mouse
- The security contact is security@hywarp.com

## 2026-11-29: Wording pass on the text people read

- Server field messages are whole sentences in the form of the slug ones: the destination ("The destination must start with http:// or https://."), title, expiry ("Choose a time in the future."), tags, hosts, organization addresses and roles, passwords, token expiry and the setup wizard. The meaning, limits and security properties are unchanged; no message says more than before
- The landing page lost its placeholder sentence and generic feature list, the error pages say what to do next, and the default titles for network and server failures are sentences; empty states, toasts and dialog descriptions use short link, slug, destination, workspace and organization alike
- The 410 page tells a visitor to ask the person who shared the link; the preview page's button reads "Continue to this address"
- The CSV import's row messages are whole sentences that read in the Message cell next to Row and Column ("This column is required.", "Use a UTC date and time such as 2030-12-31T23:59:59Z.", "This slug is already on row 2. Choose another."), and reuse the shared expiry and slug-taken messages. Startup configuration errors, the setup and password reset command lines, and the service errors are sentences too, with the variable name kept ("PORT must be between 1 and 65535.")

## 2026-11-29: Accessibility and narrow screens

- Focus: every control draws the ring colour at full strength (3.20:1 on white, 4.88:1 on the dark background) instead of at half (1.71:1 and 2.03:1), and anything without its own style gets a 2px outline. Menu, select and command items show an outline on keyboard focus, not only a faint tint
- Keyboard and names: the skip link reaches `main` (it pointed at an id nothing had); the theme switch is a radio group that announces the current theme; the tag input is named by its field label, its error is tied to it and announced, and its remove buttons are 24px; the settings page select has a name; the logo is hidden from screen readers next to the product name
- Motion stops under `prefers-reduced-motion`; clickable roles show a pointer
- Narrow screens: every table's actions column stays in view while the table scrolls sideways; long reasons wrap; dialogs scroll inside the screen; the sign-in and sign-up pages scroll instead of cutting off the top of a tall form; dialog close buttons are 32px
- Consistency: one `h1` per page with sections as `h2`, the same title size and spacing on every page, and the password field styled like the other inputs
- The bots part of the click chart and the search shortcut hint now meet contrast (4.81:1 on white)
- The preview and `410` pages share one inline stylesheet: dark mode from the system, a gutter on phones, a 44px Continue button with a focus outline, and the muted text on white in light mode (4.81:1, was 4.41:1)
- Proposed, not made, since they change ADR 0007's colours: `--input` to `oklch(0.66 0.01 56)` in light (3.12:1 on white, now 1.26:1) and `oklch(1 0 0 / 35%)` in dark (3.14:1, now 1.48:1), for input, select and switch edges; the light `--ring` to `oklch(0.62 0.11 62)` (3.44:1 on a highlighted menu item, now 2.93:1); the light `--muted-foreground` to `oklch(0.54 0.013 58.071)` (4.66:1 on `--muted`, now 4.41:1)

## 2026-11-30: No repository skills, no template record file

- The `disk-wear` skill left the repository, and with it the shared skills folder and its `.claude`, `.gemini` and `.codex` links; SSD wear is a concern of the machines, not of this project
- `.nt-template.json` is gone; AGENTS.md keeps the template and the commit the project was created from (`132671b`), which is the base for the next template sync

## 2026-11-30: Project domain

- The project's domain is hywarp.com: the website in the README and the `homepage` of every crate, and the security contact security@hywarp.com. A short-link domain is each installation's own choice (`SHORT_URL`, [ADR 0014](docs/adr/0014-short-link-domain.md)); the project needs none

## 2026-11-29: Restoring a live user changes nothing

- `restore_user` touched `updated_at` and recorded a `restored` version for a user who was not deleted, then answered that there was no such deleted user. It now leaves a live user as it is, as `restore_link` does

## 2026-11-29: Fixes from a browser test

- A second browser run on the merged branch confirmed the fixes: unknown slugs answer `404` with the new page, the `410` and preview pages carry the new copy and style, the export has the `tags` column, the takedown notice wraps, and signing in answers this sign-in's time
- Signing in, with or without the TOTP step, now answers the user with this sign-in as `last_login_at`; the dashboard showed "Never" right after the first sign-in
- The link form's slug errors are whole sentences: "This slug is reserved. Choose another.", "This slug is taken. Choose another." and "Use 1 to 64 letters, digits, dashes or underscores." The other field messages (target, title, expiry, tags, and the CSV import's per-row copies of the taken message) are still fragments that start with "must" or "is"
- The not found, forbidden, unauthorized, maintenance and general error pages lost the template's stock copy
- A disabled link has the neutral outline badge; red stays for Blocked and Taken down. The takedown notice under a slug wraps inside its column
- The preview page `/{slug}+` names the organization of a link in one ("Shared in Acme") and says nothing about a personal workspace; the personal workspace's name no longer leaves the database for the preview

## 2026-11-29: Tags in CSV files, and 404 for unknown slugs

- The CSV export has a `tags` column, last so files read by position keep their columns, and the import reads it ([ADR 0018](docs/adr/0018-csv-import-export.md)). Names are one per line of the cell: a tag name may hold commas, semicolons and quotes but never a control character, so a line break is the one separator no name can clash with. Rows follow the tag rules of one link (at most 10), missing tags are created in the import's transaction, and each is a `tag.created` event after `link.imported`. An export now imports back with its tags
- A `GET` or `HEAD` of a valid, non-reserved slug with no live link answers `404` with a small server-rendered page instead of the frontend with `200`, on both hosts ([ADR 0014](docs/adr/0014-short-link-domain.md)). Every frontend route starts with a reserved name, and a test walks `frontend/src/routes` to keep it that way. On the short host an unknown slug used to answer problem+json; it now gets the same page

## 2026-11-28: Review fixes for abuse controls and tags

- A blocked host change and the drop of the cached blocklist now run in a task of their own, so a cancelled admin request can no longer leave redirects going to a blocked host; loads that miss the cache together load it once. A link's `status` is `blocked` while its target's host is blocked (below `taken_down`). A takedown needs a live workspace, so a link of a deleted organization stays hidden from site admins ([ADR 0016](docs/adr/0016-abuse-controls.md))
- A page of links names its tags by the IDs it returned, and `tag.created` audits the tags the link write itself created. Restoring a tag may take a link past 10 tags; that is allowed and documented ([ADR 0017](docs/adr/0017-tags.md))
- Only the Content Security Policy and Referrer Policy may be set by a handler; the other security headers and the API's `no-store` are forced, so the QR code is `no-store` too
- A server now writes its pid only once it listens and has its signal handlers, so `service start` reports a server that is up and fails for one that cannot bind, and `service stop` never kills one still starting; this fixes a flaky service test

## 2026-11-28: CSV import and export of links

- `GET` and `POST /api/v1/workspaces/{id}/links.csv` ([ADR 0018](docs/adr/0018-csv-import-export.md)): the export is every member's, with cells a spreadsheet would run as formulas prefixed with `'`; the import is for Members and up, reads columns by header, checks every row by the create path's rules (slugs unique within the file too), and creates every link with its history in one transaction or none, answering `422` with per-row errors. 1 MiB and 5000 rows at most, every row counted against `LINK_CREATE_PER_HOUR`, one `link.imported` audit event
- The RFC 4180 reader and writer are our own, in `hywarp-links` with no dependency, with a `csv` fuzz target that checks the round trip; `hywarp-links` also gained `utc_label` and `parse_utc`
- The export has a `status` column (`active`, `expired`, `disabled`, `taken_down`) that the import ignores, and every imported row goes through the blocked-host check of single link creation ([ADR 0016](docs/adr/0016-abuse-controls.md))
- The Links page has Export and Import buttons; the import dialog lists the rows to fix

## 2026-11-28: Tags

- Links carry tags ([ADR 0017](docs/adr/0017-tags.md)). A tag belongs to one workspace, is unique among its live tags without regard to case (a stored lower-case `name_key` under a unique index, portable to every engine) and is a full record: soft delete, restore and `tags_history`. The join table `link_tags` is the one light exception: it has no history of its own, since every version of a link in `links_history` now keeps the names it had, written in the same transaction. A deleted tag keeps its rows and is only hidden, so a restore brings it back to the same links. Migration 0011, a `tags` fuzz target for the name rules, `?tag=` on the link list, and tag chips, a filter, a tag input and a management dialog in the dashboard

## 2026-11-28: Test databases cleaned up

- The test PostgreSQL filled its RAM disk with 126 GB of test databases, since tests never drop their own (their pool is still open when they end), and every PostgreSQL run then failed. The first test of each run now drops test databases more than 30 minutes old, and `scripts/test-db.sh` caps each server's RAM disk at `HYWARP_TEST_DB_RAM` (default 48g) so it can never take the host's memory. A generic fix for the template

## 2026-11-28: Abuse controls

- Site admins block target hosts and take down links by slug ([ADR 0016](docs/adr/0016-abuse-controls.md), migration 0010). A pattern is a lower-case ASCII host name and blocks its subdomains too; it is refused on link create and update (`422`, "That destination is blocked.") and makes existing links answer `410 Gone`. The blocklist lives in memory, loaded on first use and dropped after each change, so redirects never query it
- A takedown makes one link answer `410` on the main and short hosts; the admin sees only its slug, target and workspace name. The link's creator and its workspace's Admins and Owners see the reason; nobody in the workspace can change, delete or restore it until an admin lifts the takedown
- Both keep authors, soft deletes with restore, history and audit events. New fuzz target `blocklist`; admin pages Blocked hosts and Takedowns in the dashboard
## 2026-11-28: Link preview page

- `GET` or `HEAD` `/{slug}+` answers a small server-rendered page with the destination as escaped text, the title, the workspace name and a Continue link, so a visitor can see where a short link goes before following it. It counts no click and no redirect, is `no-store`, sends `Referrer-Policy: no-referrer` and its own strict `Content-Security-Policy` with no script, and is answered on the short host too (the short host rule of [ADR 0014](docs/adr/0014-short-link-domain.md) now allows one trailing `+`). Expired and disabled links answer their `410`. `link_target` returns the title and workspace name from the join it already did, so the redirect is still one query. The Links page has a Copy preview link action

## 2026-11-28: Last Owner deleted

- Deleting a user's account now hands on, in the same write, every organization they were the only live Owner of: the longest-standing live Admin becomes Owner, else the longest-standing live Member; Viewers never are. An organization with nobody else left is deleted softly with the user and can be restored. One with Viewers only waits for a site admin, who lists such organizations and makes an existing member Owner (`/api/v1/admin/organizations`, refused while there is an Owner); the Users page shows them. Restoring the user undoes no promotion ([ADR 0012](docs/adr/0012-organization-details.md)). Each organization is locked before it is counted, and a PostgreSQL test deleting two co-Owners at once failed without the lock

## 2026-11-28: Link expiry and disabling

- A link can carry an expiry and be switched off ([ADR 0015](docs/adr/0015-link-expiry.md)): both answer `410 Gone` with a small page that never names the target, on the main and the short host, `GET` and `HEAD`, count no click, and keep the slug (an expired link stays owned, so nobody else can take an address people still have). Status (`active`, `expired`, `disabled`) is derived by one pure function, so the redirect and the JSON agree, and the redirect is still one query. Migration 0009 adds `expires_at` and `disabled_at` to `links` and `links_history`. The dashboard shows a status badge and the link dialog has an expiry picker and a Disabled switch

## 2026-11-28: QR codes for short links

- `GET /api/v1/links/{id}/qr.svg` draws a live link's short URL as an SVG QR code with the pure Rust `qrcode` crate (SVG rendering only, no image dependencies), for every member and `404` for others. The response sets `Cache-Control: private` and its own locked down `Content-Security-Policy`, so the security headers middleware now keeps headers a handler already set. The Links page has a QR code action with a preview and SVG and PNG downloads (the PNG is drawn client-side on a canvas)

## 2026-11-28: Concurrent Owner changes

- Two Owners demoting or removing each other at once on PostgreSQL could both succeed and leave an organization without an Owner: under READ COMMITTED each write counted the other Owner. A role change or removal now locks the organization's row first in the same transaction, so such writes run one after another ([ADR 0012](docs/adr/0012-organization-details.md)). A PostgreSQL test runs both writes at once and failed before the fix with no Owner left

## 2026-11-28: Bounded click queue

- Redirects no longer spawn a task per click: they offer it to a queue of 1024 drained by one background worker ([ADR 0013](docs/adr/0013-click-statistics.md)). A full queue drops the click and counts it in `hywarp_clicks_lost_total`; lost clicks are logged only at power-of-two totals, so a flood cannot flood the log. Queued clicks are lost at shutdown. Merging identical clicks was left out to keep the worker simple

## 2026-11-28: Database URL masking

- `Database::masked` showed a password typed with a raw `/`, `?` or `#` (for example `postgres://app:pa/ss@db/app`), because it cut the authority at the first `/` before looking for credentials. Everything up to the last `@` now counts as credentials. Found by the `config_values` fuzz target, whose check is now exact: with a password, the masked URL is `scheme://user:***@host`. The bug came from the template

## 2026-11-28: Organizations

- Organizations as decided in [ADR 0011](docs/adr/0011-organizations.md), with the details in [ADR 0012](docs/adr/0012-organization-details.md): created from the dashboard or at sign-up (the creator is Owner, a taken slug is a field error, never a join), renamed, deleted softly and restored by Owners, with history
- Invitations by email only: single use, a week long, bound to the invited email, stored as the SHA-256 of their token, 20 per inviter per 15 minutes, listed and revoked by Admins and Owners. A sign-up from an invitation starts confirmed and joins at once
- Members: listed by every member, roles changed and members removed by Admins and Owners (only Owners touch Owners), leaving for everyone; the last Owner stays. Migration 0007 gives memberships an ID and soft removal, and adds history for workspaces, memberships and invitations
- Every route answers `404` to non-members, site admins included; tests run each role against each action on SQLite and PostgreSQL. A new fuzz target covers organization slugs
- Frontend: an Organizations page, organization settings with members and invitations, the `/invite` page, the sign-up fields and a "Create organization" entry in the Links page's workspace switcher

## 2026-11-28: Click statistics

- Each `GET` redirect counts a click in the background, per link, UTC day, referrer host and bot flag (migration 0008, [ADR 0013](docs/adr/0013-click-statistics.md)). No address, user agent or full referrer is kept; at most 25 hosts per link and day, the rest counted under no host. `HEAD` and non-redirects are not counted. A failure to count is logged and counted in `hywarp_clicks_lost_total`, never shown to the visitor
- The counter table is an exception to ADR 0009 (no soft delete, history or authors): it aggregates events, and a deleted link keeps its counts
- `GET /api/v1/links/{id}/stats`, readable by every member of the workspace; links carry `clicks`. The dashboard has a click column and a statistics dialog with a per-day chart drawn without a chart library
- `hywarp_links` gained `referrer_host`, `is_bot` and `day_label`, with a fuzz target `clicks`

## 2026-11-28: Link creation limit and a short-link domain

- Link creation is limited per user per hour (`LINK_CREATE_PER_HOUR`, default 120), by session and API token together, with the sign-in limiter given a configurable window; over the limit answers `429` with `Retry-After`
- Optional `SHORT_URL` ([ADR 0014](docs/adr/0014-short-link-domain.md)): `short_url` is built from it, and on that host only slug redirects and `/healthz` answer (the rest is `404`, no cookies). The host is matched by the `Host` header ignoring case, port and a trailing dot, so the two hosts must differ; targets may not point at either

## 2026-11-27: Short links and personal workspaces

- Workspaces, memberships, links and link history (migration 0006). Every user gets a personal workspace, as its owner, in the same transaction that creates them; users made before the migration get theirs from it. Organizations share the tables ([ADR 0011](docs/adr/0011-organizations.md)) and have no API yet
- Links answer at `/{slug}` with a `302` and `no-store`. Slugs are one case-sensitive address space across workspaces, and names the application uses are reserved; a test keeps every frontend route reserved. Generated slugs are 7 characters from a 32 letter alphabet without `0`, `1`, `l` and `o`
- Targets refuse credentials in the URL and this service's own host (no chained short links), need an ASCII host, and are percent-encoded so they are always a valid `Location` header
- The rules live in the new `hywarp-links` crate, with no I/O, and have a fuzz target
- `scripts/ram-target.sh` now also points `TMPDIR` at RAM: the tests' SQLite files and `cargo install` builds were going to `/tmp`, which is on disk on the build servers. A generic fix for the template
- The dashboard's Links page: a workspace switcher (shown with more than one workspace), search, paging, create and edit with a generated slug when none is given, copy, delete, history, and deleted links with restore for admins and owners. Controls follow the caller's role (`frontend/src/lib/permissions.ts`); the server decides
- Restoring a link that is not deleted keeps no version. The template's `restore_user` has the same flaw (it records a `restored` version and touches `updated_at`); to fix upstream

## 2026-11-27: Created from the template

- Created from `git@code.nettantra.com:templates/rust-web-application-template.git` (`development` at `132671b`) with `scripts/init-project.sh`: name `hywarp`, display name HyWarp, repository https://github.com/hyscaler/HyWarp, license `AGPL-3.0-or-later`, open source yes, PostgreSQL yes, MySQL and MariaDB no, landing page yes, self sign-up yes, email yes, single sign-on yes, two-factor sign-in optional, audit log yes, API tokens yes, metrics yes, record authors yes, soft deletes yes, history yes, base color stone, theme system, port 8080, sign-ins last 168 hours without use and 30 days at most, start-at-boot files yes, macOS archives no, Windows archives no, Docker yes
- A private planning repository was set up from the planning template; it is named in the git-ignored `AGENTS.local.md` and cloned into `repos/`
- Bronze branding: Stone grays with a bronze primary, ring and sidebar highlight, checked for WCAG AA contrast in light and dark themes
- CI moved from the template's GitLab pipeline to GitHub Actions (`.github/workflows/ci.yml`), which run only for `test-*` and `vX.Y.Z` tags and publish GitHub releases. Jobs build on the runners' own disks: GitHub-hosted runners are throwaway VMs
- Personal workspaces and organizations designed with the requester ([ADR 0011](docs/adr/0011-organizations.md)): many organizations per user, joining by invitation only, Owner, Admin, Member and Viewer roles, links changeable by their creator or an Admin or Owner, and site admins kept out of organization links
- Open: the Rust gates were not run during setup; the security contact is a placeholder; the domains are not chosen
