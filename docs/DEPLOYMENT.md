# Deployment

## The archive

Each release has an archive per platform, `SHA256SUMS.txt` and a CycloneDX SBOM:

| System | Archive |
| --- | --- |
| Linux x86_64, ARM64 (static, musl) | `hywarp_<version>_linux_amd64.tar.gz`, `hywarp_<version>_linux_arm64.tar.gz` |
| macOS Intel, Apple silicon (macOS 11 or later) | `hywarp_<version>_macos_amd64.tar.gz`, `hywarp_<version>_macos_arm64.tar.gz` |
| Windows x86_64 | `hywarp_<version>_windows_amd64.zip` |

An archive holds one folder:

```
hywarp/
  hywarp            the binary, frontend included (hywarp.exe on Windows)
  .env.example     every setting, documented
  README.txt       quick start
  LICENSE, THIRD_PARTY.md
  install-...      the start at boot for this system (below)
```

That folder is the installation. Everything the server writes stays in it, private to the user running it:

| Path | What |
| --- | --- |
| `.env` | Configuration and secrets, mode 0600; the server refuses a readable one (on Windows, where there are no modes, the folder's access list protects it) |
| `data/hywarp.db` | The SQLite database, if chosen |
| `logs/hywarp.log` | Service output, rotated at 10 MiB, five kept |
| `run/` | `hywarp.lock` (held while running), `hywarp.pid`, `hywarp.stop` |

`HYWARP_HOME` moves the installation folder away from the binary's.

## Install

Run it as an ordinary user, never root (it refuses).

Linux (the binaries are static; no libraries are needed):

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
tar -xzf hywarp_0.2.1_linux_amd64.tar.gz
cd hywarp
./hywarp service start      # prints the setup secret
```

macOS:

```sh
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
tar -xzf hywarp_0.2.1_macos_arm64.tar.gz
xattr -dr com.apple.quarantine hywarp     # see Unsigned binaries
cd hywarp
./hywarp service start
```

Windows, in PowerShell:

```powershell
Get-FileHash hywarp_0.2.1_windows_amd64.zip    # compare with SHA256SUMS.txt
Unblock-File hywarp_0.2.1_windows_amd64.zip
Expand-Archive hywarp_0.2.1_windows_amd64.zip -DestinationPath $env:LOCALAPPDATA
cd $env:LOCALAPPDATA\hywarp
.\hywarp.exe service start
```

On Windows `.env` has no mode bits, so keep the folder where only you can read it: a folder in your profile, such as `%LOCALAPPDATA%`, is private by default. `install-task.ps1` (below) also limits the folder to you, SYSTEM and Administrators. When a script captures the output of `hywarp.exe service start` through a pipe, the pipe stays open until the server stops, because Windows passes the caller's handles to the server; redirect that output to a file instead.

## Unsigned binaries

The macOS and Windows binaries are not signed or notarized.

- **macOS**: a browser marks a download as quarantined, and macOS then refuses to run the binary ("cannot be opened because the developer cannot be verified", or on newer releases "Apple could not verify it is free of malware"). Remove the flag from the unpacked folder once: `xattr -dr com.apple.quarantine hywarp`. A download with `curl` is not quarantined. Do this before `install-launchd.sh` too
- **Windows**: SmartScreen may show "Windows protected your PC" on the first run. Choose "More info", then "Run anyway". `Unblock-File` on the zip before unpacking it avoids the prompt. PowerShell's default policy blocks scripts, so run `install-task.ps1` with `-ExecutionPolicy Bypass`, as shown below

## Behind a reverse proxy

Keep `BIND_HOST=127.0.0.1`, put nginx or Caddy in front with TLS, and set `BEHIND_PROXY=true` and `PUBLIC_URL=https://...`. With an `https` public URL the session cookie is `Secure` and HSTS is sent. The proxy must set `X-Forwarded-For`; without `BEHIND_PROXY` the header is ignored, so clients cannot forge their address.

## A separate short-link domain

Set `SHORT_URL=https://short.example` to address links there, apart from `PUBLIC_URL` ([ADR 0014](adr/0014-short-link-domain.md)). Point both names at the same process and make the proxy pass the original `Host` header on (nginx: `proxy_set_header Host $host;`). The short host answers redirects and `/healthz` only; the hosts must differ, since ports are not compared.

## Several instances

Several servers can serve one installation behind a load balancer, on one PostgreSQL database ([ADR 0024](adr/0024-several-instances.md)). Any request may reach any server: no sticky sessions are needed.

- **PostgreSQL only.** A SQLite database serves one server; a second server on the same file stops with a message
- **Each server its own folder**, on its own machine or not: its own `.env`, `data/`, `logs/` and `run/`. Never point two servers at one folder: the second refuses to start while the first holds `run/hywarp.lock`
- **One database**: the same `DATABASE_URL` everywhere
- **The same settings** in every `.env`, or the servers answer differently: `PUBLIC_URL`, `SHORT_URL`, `BEHIND_PROXY=true`, the single sign-on settings (`OIDC_*`, with `PUBLIC_URL/api/v1/auth/sso/callback` registered once), `SMTP_URL` and `SMTP_FROM`, the CAPTCHA settings, `SESSION_TTL_HOURS` and `SESSION_MAX_DAYS`, `LINK_CREATE_PER_HOUR`, and `ANALYTICS_DETAILED` and `ANALYTICS_RETENTION_DAYS`
- **May differ**: `BIND_HOST`, `PORT`, `LOG_FORMAT`, `LOG_LEVEL`, and `METRICS_TOKEN`. `GEOIP_DATABASE` names a file in each server's folder: give every server the same file
- **Set up once.** Run the setup wizard on one server, then copy its `.env` to the others' folders and change only what may differ. A wizard run on a second server against the same database creates no account and joins the installation
- **Bind each server where the load balancer reaches it** and nothing else does: `BIND_HOST` stays `127.0.0.1` when the proxy runs on the same machine, or a private address otherwise

An nginx upstream over two servers on ports 8080 and 8081:

```nginx
upstream hywarp {
    server 127.0.0.1:8080 max_fails=3 fail_timeout=10s;
    server 127.0.0.1:8081 max_fails=3 fail_timeout=10s;
}

server {
    listen 443 ssl;
    server_name links.example.com;
    # ssl_certificate and ssl_certificate_key as for one server

    location / {
        proxy_pass http://hywarp;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_next_upstream error timeout http_502 http_503;
    }
}
```

Point the load balancer's health check at `/readyz`, which answers `200` only while that server reaches the database.

What to expect:

- Sessions, single sign-on, and the limits on failed logins, TOTP codes, sign-ups, password resets and invitations are shared: attempts spread over the servers count together
- A blocked host reaches every server within 5 seconds of the change; on the server that made it, at once. Takedowns apply everywhere at once
- Per server: the limit of `LINK_CREATE_PER_HOUR` and of screen size reports (so N servers allow N times those), the setup wizard's secret, `/metrics` (scrape every server and sum in Prometheus), and the logs
- Upgrades: replace the binary of every server. The first to start migrates while the others wait; a server still on the old binary keeps running, but an old binary refuses to start on a database a newer one migrated

## Start at boot

The service commands manage the process, not the boot. Each archive carries what starts the server at boot on its system; stop the background copy first (`./hywarp service stop`), since the system then runs the server itself:

- **Linux** (systemd): `sudo ./install-systemd.sh` writes `/etc/systemd/system/hywarp.service` for this folder and the user that owns it, then enables and starts it. The unit runs `hywarp start` in the foreground as that user, restarts it on failure, keeps its log in the journal (`journalctl -u hywarp`), and confines it: no new privileges, a read-only system except the installation folder, a private `/tmp`, no capabilities. `--print` shows the unit without installing it; `--uninstall` stops and removes it
- **macOS** (launchd): `sudo ./install-launchd.sh` writes `/Library/LaunchDaemons/com.hywarp.server.plist` for this folder and the user that owns it, and loads it. launchd runs `hywarp start` in the foreground as that user from boot, without anyone signed in, restarts it when it fails, and appends its output to `logs/hywarp.log` (`./hywarp service log`). `--print` shows the property list; `--uninstall` stops and removes it
- **Windows** (Task Scheduler): from an elevated PowerShell in the folder, `powershell -ExecutionPolicy Bypass -File .\install-task.ps1` registers the task `HyWarp`, which runs `hywarp.exe start` at boot as the user running the script, without that user signed in (an S4U logon, with no stored password) and not elevated. Its output goes to `logs\hywarp.log`. The script limits the folder to that user, SYSTEM and Administrators. `-Print` shows what it would register; `-Uninstall` stops and removes the task. `-User` registers it for another account
- **Linux without root** (cron): `./install-cron.sh`, run as the user that owns the folder, adds an `@reboot` line for this folder to that user's crontab and starts the server. cron starts it once at boot and does not restart a server that fails; the log is `logs/hywarp.log`. `--print` shows the line; `--uninstall` removes it. On macOS the same line can be added by hand: `@reboot /opt/hywarp/hywarp service start`

The server these start is the same one `service start` runs, so `hywarp service status`, `service log` (macOS and Windows) and `service stop` work on it. A server stopped with `service stop` exits cleanly, and the system leaves it stopped until the next boot; one that fails is restarted (systemd and launchd after 5 seconds; the task asks Task Scheduler to retry up to three times, a minute apart). Why each system starts it this way is in [ADR 0019](adr/0019-start-at-boot.md).

## Upgrade

1. Back up `.env` and the database
2. `./hywarp service stop`
3. Replace the binary with the new one
4. `./hywarp service start`: migrations run on start (or run `./hywarp migrate` first to see them apply)

## Operate

- `./hywarp service status` (exit code 3 when stopped), `./hywarp service log -n 100`, `./hywarp service log -f`
- `/healthz` answers while the process runs; `/readyz` answers `200` only when the database answers
- Logs are JSON lines by default (`LOG_FORMAT=text` for people); `LOG_LEVEL` takes a tracing filter such as `info,hywarp_http=debug`
- Single sign-on: set `OIDC_ISSUER`, `OIDC_CLIENT_ID` and `OIDC_CLIENT_SECRET` (`.env.example`), and register `PUBLIC_URL/api/v1/auth/sso/callback` at the provider
- Email: set `SMTP_URL` and `SMTP_FROM` in `.env` for password resets and sign-up confirmation (`.env.example` shows the forms); without them those features are off
- CAPTCHA: see [CAPTCHA](#captcha-optional) below
- Metrics: set `METRICS_TOKEN` in `.env` and scrape `/metrics` with `Authorization: Bearer <token>` (docs/API.md)
- Limits: `LINK_CREATE_PER_HOUR` (default 120) caps the links one user may create per hour; more answers `429` with `Retry-After`
- Detailed analytics: see [Detailed analytics](#detailed-analytics-optional) below
- Audit log: events are deleted after `AUDIT_RETENTION_DAYS` (default 365, 30 to 3650) and their client address is cleared after `AUDIT_IP_RETENTION_DAYS` (default 90), by the hourly sweep ([ADR 0028](adr/0028-audit-retention.md)). An organization's activity page reads the same events, so it loses them at the same time
- `./hywarp admin reset-password <email>` resets a password and ends that account's sessions

## CAPTCHA (optional)

A challenge on the sign-up and forgot-password forms, and on sign-in after failed attempts (ADR 0020). Off until `.env` has all three of:

```sh
CAPTCHA_PROVIDER=turnstile        # or hcaptcha, or recaptcha
CAPTCHA_SITE_KEY=...              # the public key, shown to browsers
CAPTCHA_SECRET_KEY=...            # the private key, kept on the server
```

Then restart the service (`./hywarp service stop`, `./hywarp service start`). `./hywarp config check` shows the provider and site key, and stops with a message when a setting is missing or wrong.

| Provider | Where the keys come from | Notes |
| --- | --- | --- |
| `turnstile` | Cloudflare dashboard, Turnstile, add a widget for the host of `PUBLIC_URL` | Managed mode usually asks nothing of the visitor |
| `hcaptcha` | hCaptcha dashboard: a site key per site, the secret from the account settings | |
| `recaptcha` | Google reCAPTCHA admin console: type **v2, "I'm not a robot" checkbox**, with the host of `PUBLIC_URL` as a domain | v3 and Enterprise keys do not work |

- The server calls the provider over HTTPS (port 443) for each checked form: allow that through an outbound firewall. If the provider cannot be reached, sign-ups and password reset requests answer `503` until it can
- `CAPTCHA_SEND_CLIENT_IP=true` also sends the visitor's address with each check. Leave it off unless the provider's fraud checks need it; behind a proxy it needs `BEHIND_PROXY=true` to be the real address
- The Content Security Policy opens for the chosen provider by itself. A proxy in front that sets its own policy must allow the same sources (the table in ADR 0020)
- What the provider learns about visitors: docs/SECURITY_MODEL.md, "What leaves the installation"

### Test keys

Each provider publishes keys for trying the flow by hand without an account. They always pass (or always fail), so never run a public installation with them. Check the provider's documentation for the current values.

| Provider | Site key | Secret key | Result |
| --- | --- | --- | --- |
| `turnstile` | `1x00000000000000000000AA` | `1x0000000000000000000000000000000AA` | Always passes |
| `turnstile` | `2x00000000000000000000AB` | `2x0000000000000000000000000000000AA` | Always fails |
| `hcaptcha` | `10000000-ffff-ffff-ffff-000000000001` | `0x0000000000000000000000000000000000000000` | Always passes |
| `recaptcha` | `6LeIxAcTAAAAAJcZVRqyHh71UMIEGNQ_MXjiZKhI` | `6LeIxAcTAAAAAGG-vFI1TnRWxMZNFuojJ4WifJWe` | Always passes, with a warning in the widget |

To check an installation: open `/sign-up` and see the widget, submit once without solving it ("Complete the challenge to continue."), then solve it and sign up. Fail a sign-in three times and see the widget appear on `/sign-in`.

## Detailed analytics (optional)

By default HyWarp counts clicks per link, day and referring site and keeps nothing about the people who click ([ADR 0013](adr/0013-click-statistics.md)). Detailed analytics ([ADR 0022](adr/0022-detailed-analytics.md)) add a row per click and a page per link with visitors, devices, browsers, screen sizes, places and the single clicks.

```
ANALYTICS_DETAILED=true
ANALYTICS_RETENTION_DAYS=90                 # 1 to 3650
ANALYTICS_IDENTIFIER_DAYS=30                # 1 to the retention
ANALYTICS_SCREEN=outside-europe             # or everywhere, or never
ANALYTICS_HONOUR_GPC=true                   # Sec-GPC: 1 and DNT: 1 keep no row
GEOIP_DOWNLOAD=true                         # the default; false makes no outbound call
GEOIP_DATABASE=                             # optional: a file of your own instead
MAXMIND_ACCOUNT_ID=                         # optional: MaxMind's GeoLite2 City instead of DB-IP's
MAXMIND_LICENSE_KEY=                        # with the account ID; a secret
```

**Read this before turning it on.** Each click then stores the visitor's full IP address and user agent for a while, with the device, referring site, country and city and, for visitors outside Europe, the screen size. IP addresses and user agents are personal data in many jurisdictions, the EU and the UK among them. An installation that turns this on needs:

- a privacy notice that says what is collected by its short links, why, and for how long. HyWarp can publish it from its own folder and link to it from the brief page and the sign-up form: see [Your own pages](#your-own-pages)
- a retention period it can defend. 90 days is a default, not advice; shorter is easier to justify
- a way to answer a request to erase one person's data (below)

[Running it under the GDPR](#running-it-under-the-gdpr) below says what the settings do for that and what is left to you.

Who sees what:

- Every member of a link's workspace, viewers included, sees its counts and breakdowns (devices, systems, browsers, screen sizes, countries, cities and their positions on a map) and its single clicks: time, device, system, browser, referring site, bot flag, screen size, country and city. They can export the clicks as CSV
- Nobody sees a visitor's address or user agent through HyWarp: not members, not Owners, not site admins. No page, API answer or export holds them
- The addresses and user agents are still stored for `ANALYTICS_IDENTIFIER_DAYS`, and whoever runs the installation can read them in the database. That is why the privacy notice is still needed

What changes for visitors:

- A browser located outside the EEA, the UK and Switzerland gets a brief page before the redirect, which reports its screen size and goes on. It adds one request to the click. Everyone else, and crawlers, link previews, scripts and command line clients, keep the plain `302`
- A browser that sends `Sec-GPC: 1` or `DNT: 1` is counted and nothing more: no row, no page
- The destination sees the short link host as the referrer, no longer the site the visitor came from

Settings:

- `BEHIND_PROXY` must be right first. Behind a proxy without `BEHIND_PROXY=true`, every click stores the proxy's address
- `ANALYTICS_RETENTION_DAYS`: click rows older than this are deleted for good, every hour. The daily counts stay, so totals and charts survive. The sweep also runs with `ANALYTICS_DETAILED` off, so turning it off lets the kept rows run out; `ANALYTICS_RETENTION_DAYS=1` removes them within a day
- `ANALYTICS_IDENTIFIER_DAYS` (default 30, at most the retention): the address and user agent of a click row older than this are blanked, every hour, and the row is kept. Breakdowns and the clicks list do not change. Unique visitors are counted once a day by a key made of a secret of that day, the address and the user agent; the secret is deleted after two days, so a blanked row cannot be tied to an address again. A visitor on three days counts three times
- `ANALYTICS_SCREEN`: `outside-europe` (the default) shows the brief page only to browsers the GeoIP database places in a known country outside the EU, Iceland, Liechtenstein, Norway, the United Kingdom and Switzerland; an unknown place, and every click while no GeoIP database is in place, counts as Europe. `everywhere` shows it to every browser: reading the screen size runs a script on the visitor's device, which in Europe needs the visitor's consent, so choose it only if you collect that consent yourself. `never` turns the page off
- `ANALYTICS_HONOUR_GPC` (default `true`): a request with `Sec-GPC: 1` (Global Privacy Control) or `DNT: 1` is counted in the daily counts only. Totals and the chart include such clicks; breakdowns and visitors do not
- Country and city come from [DB-IP's IP to City Lite](https://db-ip.com/db/download/ip-to-city-lite) database, which the server downloads itself into `data/geoip/` and refreshes: it looks once a day whether this month's file is out (DB-IP publishes on the first days of each month) and fetches it once. The download runs in the background, so the server starts and redirects without it; until the first file is in place, a few minutes after the first start, no place is kept and the analytics page says so. A failed or corrupt download is logged and the previous file stays in use. The file is about 60 MB to download and 130 MB on disk and in memory. It needs outbound HTTPS to `download.db-ip.com`
- DB-IP Lite is licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/): the analytics page links to db-ip.com under its places, as the licence asks. Keep that link if you change the page
- With `MAXMIND_ACCOUNT_ID` and `MAXMIND_LICENSE_KEY` set (both or neither), the server downloads [MaxMind's GeoLite2 City](https://dev.maxmind.com/geoip/geolite2-free-geolocation-data) instead, into the same folder, with the same checks. See [MaxMind GeoLite2](#maxmind-geolite2) below
- `GEOIP_DOWNLOAD=false` turns the download off, for an installation that must make no outbound calls. Then no location is kept, unless:
- `GEOIP_DATABASE` names an MMDB file of your own, relative to the installation folder or absolute; then nothing is downloaded. [MaxMind GeoLite2](https://dev.maxmind.com/geoip/geolite2-free-geolocation-data) (free account) or a DB-IP Lite file both work; replace the file when a new one comes out and restart. It is read into memory when the server starts, and a file that cannot be read stops the start with a message; `./hywarp config check` shows the same
- A link keeps at most 10 000 click rows per day; clicks beyond that are counted but leave no row

### MaxMind GeoLite2

To use MaxMind's free GeoLite2 City in place of DB-IP's database:

1. Create a free GeoLite account at [maxmind.com](https://www.maxmind.com/en/geolite2/signup). Creating it means accepting the [GeoLite End User License Agreement](https://www.maxmind.com/en/geolite2/eula): each operator accepts it for their own installation; HyWarp cannot do that for you
2. Signed in, open "Manage license keys" and generate a license key. Note the account ID shown on the same page
3. Put both in `.env` and restart:

```
MAXMIND_ACCOUNT_ID=123456
MAXMIND_LICENSE_KEY=your-license-key
```

What the server then does:

- Once a day it asks MaxMind for the SHA-256 of the newest GeoLite2 City archive, and downloads the archive (a few tens of MB) only when that changed; MaxMind publishes about twice a week. The archive must match the checksum, only `GeoLite2-City.mmdb` is taken from it, and it replaces the file in use as DB-IP's does. A failure is retried after an hour, then two, four and so on, at most a day apart. That is a few requests a day, well under the 30 downloads a day MaxMind allows a GeoLite account
- It needs outbound HTTPS to `download.maxmind.com` and to `mm-prod-geoip-databases.a2649acb697e2c09b632799562c076f2.r2.cloudflarestorage.com`, where MaxMind redirects downloads. The account ID and key go only to the first, in HTTP basic authentication
- A wrong account ID or key is logged as "MaxMind refused the account ID or license key" at each try; the server keeps running with the file it has, or none. `./hywarp config check` shows the account ID and the key as `***`; the key is never logged
- DB-IP's files in `data/geoip/` are deleted once GeoLite2 is in place, and GeoLite2's when the account is removed from `.env`. With `GEOIP_DOWNLOAD=false` nothing runs, so delete `data/geoip/` yourself

What MaxMind's licence asks, and how HyWarp meets it (read the [agreement](https://www.maxmind.com/en/geolite2/eula) itself, dated 12 February 2026 when this was written; it is the one that binds you):

- **Attribution.** The analytics page shows "This product includes GeoLite Data created by MaxMind, available from https://www.maxmind.com" under its places, in place of the DB-IP credit, whenever the database in use is a GeoLite one (by the type in its own metadata, also for a GeoLite file named in `GEOIP_DATABASE`). Keep that line if you change the page
- **Keep it current, delete old copies.** The agreement asks for each new release to be used promptly and for older copies to be destroyed within 30 days of a newer release. The server checks daily and replaces the file; a GeoLite2 file built more than 30 days ago is taken out of use and deleted even when no newer one can be fetched (a wrong key, no network), so places stop being kept until a download succeeds. A GeoLite file you name in `GEOIP_DATABASE` is yours to replace and delete in time
- **Not for identifying people.** The agreement forbids using GeoLite data to identify a person, household or street address. HyWarp keeps a city and a position rounded to about 10 km, and shows no visitor's address to anyone
- **Your own use.** Whether your use fits the agreement (for example a public service, or commercial use) is for you to check with MaxMind

### Erasing one visitor

To erase a person's click rows on request before they age out, ask them for the IP address they used and run, in the installation folder:

```sh
./hywarp admin erase-visitor --address 203.0.113.5
```

It accepts IPv4 and IPv6 in any usual spelling, deletes every click row with that address on every link (an IPv4 address also as an IPv6 socket writes it, `::ffff:203.0.113.5`), prints how many rows went, and writes a `visitor.erased` audit event with the count and not the address. The daily counts stay, as with retention. Behind a proxy without `BEHIND_PROXY=true` the rows hold the proxy's address, so this finds nothing

Rows older than `ANALYTICS_IDENTIFIER_DAYS` have no address any more, so they are not found. They also hold no user agent, and their visitor key cannot be made again once its day's secret is gone, so nothing in them ties them to the person asking. Tell them so: rows of the last `ANALYTICS_IDENTIFIER_DAYS` days were erased, and older clicks keep no address or other identifier of theirs. A click sent with `Sec-GPC: 1` or `DNT: 1` left no row at all

### Running it under the GDPR

The settings below are what HyWarp does to keep detailed analytics within the GDPR and the ePrivacy Directive. `./hywarp config check` prints them in a `Privacy:` block you can copy into your policy.

| Setting | Default | What it does |
| --- | --- | --- |
| `ANALYTICS_SCREEN` | `outside-europe` | Reads the screen size, with a script, only from browsers placed outside the EEA, the UK and Switzerland. Reading from a device needs consent there (ePrivacy Directive, Art. 5(3)), and HyWarp asks for none. The place comes from the GeoIP database on the server; no address is sent anywhere |
| `ANALYTICS_HONOUR_GPC` | `true` | Honours Global Privacy Control and Do Not Track: such a click is counted and keeps no row |
| `ANALYTICS_IDENTIFIER_DAYS` | 30 | Blanks the address and user agent of a click row after this many days |
| `ANALYTICS_RETENTION_DAYS` | 90 | Deletes click rows after this many days |
| `AUDIT_IP_RETENTION_DAYS` | 90 | Clears the address of an audit event after this many days |
| `AUDIT_RETENTION_DAYS` | 365 | Deletes audit events after this many days; organization activity loses them too |

What the server never does: set a cookie or any other identifier in a visitor's browser, send a visitor's address to anyone, or show an address or user agent to any user.

What you still have to do yourself:

- **A privacy policy** that names you as the controller and says what is collected by your short links and your accounts, why, on which legal basis, for how long (the table above), who receives it (DB-IP receives nothing about visitors; your CAPTCHA provider and SMTP server might), and how to reach you. Publish it from `public/` and set `PRIVACY_URL` so the brief page, the sign-up form and the dashboard link to it
- **A legitimate interests assessment**, if you rely on legitimate interests (Art. 6(1)(f)) for click analytics: what you need the data for, why less would not do, and why it does not override the visitors' interests. The defaults above are written to make that balance easier, not to replace it
- **A record of processing activities** (Art. 30): the short link analytics, the accounts and the audit log, each with its purpose, categories of data, recipients and the periods above
- **Answering requests**: access, erasure and objection from visitors and users, within a month. For a visitor's clicks use `admin erase-visitor` (above); for an account, the Users page
- **A data processing agreement** with your hosting provider, and with anyone else who handles the data for you
- **`ANALYTICS_SCREEN=everywhere`** only with a consent mechanism of your own in front of your links; HyWarp provides none

## Your own pages

Files in a `public/` folder in the installation folder are served as they are, on the dashboard host ([ADR 0027](adr/0027-public-pages.md)). Use it for a privacy policy, terms or an imprint; there is no other web server to run.

```
public/
  privacy/
    index.html        answers /privacy, /privacy/ and /privacy/index.html
    style.css         /privacy/style.css
  terms.html          /terms.html
  logo.png            /logo.png
```

```
PUBLIC_DIR=public         # the default; relative to this folder, or absolute; empty turns it off
PUBLIC_SCRIPTS=false      # the default: no script runs on these pages
PRIVACY_URL=/privacy      # optional: a path here or an https:// address
```

- **Edits show at once.** Files are read at each request. A new or removed top-level entry counts within 5 seconds
- **What wins.** The application's own paths come first: the API, `/healthz`, `/readyz`, `/metrics`, the dashboard's pages and its files (`/`, `/index.html`, `/assets/`, `/images/`, `/theme-init.js`). A top-level entry named like one of them is not served, and the log says so. The reserved names `about`, `docs`, `help`, `privacy`, `static` and `terms` are left to your pages. Then your files, then short links
- **Slugs.** A link cannot take the name of a top-level entry (`about-us` for `public/about-us/`, in any case): it is refused as reserved. A link made before you added such an entry is hidden by it, and the log warns at start and when the folder changes; rename the link or the entry
- **The short host** (`SHORT_URL`) serves none of these files
- **Names.** Only letters, digits, `.`, `-` and `_`; nothing that starts with a dot (`.well-known` included), no spaces. Other names are not served. A path ending in `/` asks for that folder's `index.html`; there are no directory listings
- **Links.** Symbolic links and junctions inside the folder are never followed; copy the files in. The folder itself may be a link
- **Types.** `html`, `htm`, `css`, `js`, `png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`, `ico`, `txt`, `pdf`, `woff2`, `json` and `xml` are served with their type; anything else is a download. At most 8 MiB a file. Browsers may keep a file for 5 minutes
- **Use paths from the root** in your pages (`/privacy/style.css`, not `style.css`): `/privacy` and `/privacy/` serve the same page, and a relative path reads differently from each

The pages share the dashboard's address, so a script on them could read what the API answers a signed-in visitor. That is why they run no script by default: their Content Security Policy is

```
default-src 'self'; script-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
```

Styles, images and fonts from this server work, and inline styles too. Forms, frames, plugins and anything from another site do not. `PUBLIC_SCRIPTS=true` lets script files from this server run (`<script src="/privacy/app.js">`); inline scripts never do. Turn it on only for scripts you wrote or checked, since they run with the rights of whoever is signed in.

`PRIVACY_URL` puts a Privacy link on the home page, in the dashboard's sidebar, under the sign-up form and on the brief page of detailed analytics. A path such as `/privacy` is made absolute on `PUBLIC_URL` for the brief page, which may be on the short host. `./hywarp config check` shows the folder, whether it is there, whether scripts run, and the link.

## Docker (optional)

```sh
docker build -t hywarp .
docker run -d -p 8080:8080 -v hywarp:/var/lib/hywarp hywarp
docker logs <container>    # the setup secret
```

The image runs as user 10001, keeps its installation in the `/var/lib/hywarp` volume and has a health check on `/healthz`.

## Build the archives

Each system builds its own: Linux with cargo-zigbuild and zig (both Linux targets), macOS with Xcode's command line tools and GNU tar (`brew install gnu-tar`, both macOS targets), Windows with the MSVC build tools and Python, from Git Bash.

```sh
(cd frontend && npm ci && npm run build)
scripts/package.sh x86_64-unknown-linux-musl dist
scripts/smoke-test.sh dist/hywarp_*_linux_amd64.tar.gz
```

The smoke test takes `--boot` to also install, check and remove the start at boot, which needs root or an administrator. Builds are reproducible: the same commit and toolchain give the same bytes. Build paths are remapped out of the binaries, and Windows links with `/Brepro`, so the executable holds no link time.

CI builds every archive on `test-*` and `vX.Y.Z` tags, runs the smoke test with `--boot` on Linux x86_64, macOS ARM64 and Windows x86_64, and publishes the archives as a release on `vX.Y.Z` tags, with the notes in `docs/releases/<version>.md`.
