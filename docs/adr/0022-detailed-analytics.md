# 0022: Detailed analytics, as an opt-in

- Status: Accepted
- Date: 2026-11-30
- Amends: [ADR 0013](0013-click-statistics.md)

## Context

[ADR 0013](0013-click-statistics.md) keeps one counter per link, day, referrer host and bot flag, and nothing about a visitor. The owner asked for more: a page of analytics per link with unique visitors, devices, browsers, screen sizes, places and the single clicks, which needs the address, the user agent and the screen size of each visitor. Addresses and user agents are personal data in many jurisdictions, so an installation has to choose this knowingly. Screen size is not in any request header, so a browser has to be asked for it.

## Decision

### An installation turns it on

- `ANALYTICS_DETAILED=true` in `.env` turns detailed analytics on. The default is off, and with it off everything in ADR 0013 holds as written: no row per click, no brief page, the same `302`, and the report route answers `404`
- `ANALYTICS_RETENTION_DAYS` (1 to 3650, default 90) is how long a click row lives
- `GEOIP_DATABASE` names an MMDB file for country and city. It needs `ANALYTICS_DETAILED=true`; alone it is a configuration error, like half a CAPTCHA configuration
- `hywarp config check` says what is kept and opens the GeoIP database as the server would

### What is kept

With the setting on, the daily counters of ADR 0013 are written as before, and each counted click also keeps one row in `link_visits` (migration 0013):

| Column | What |
| --- | --- |
| `clicked_at`, `day` | Unix seconds and the UTC day |
| `ip` | The full address, as the socket or the trusted proxy gave it (`BEHIND_PROXY`); empty when it is no address |
| `user_agent` | The header, cut to 512 characters, without control characters |
| `device`, `os`, `browser` | Read from the user agent (below) |
| `referrer_host`, `bot` | As in ADR 0013: the validated host only, and the bot guess |
| `screen_width`, `screen_height` | CSS pixels, when the browser reported them |
| `country`, `city` | From the GeoIP database, when one is configured |
| `screen_token` | SHA-256 of the one-time token of the screen report; cleared when used |

Still not kept: the full referrer URL, cookies, any identifier put in the browser, the path a visitor takes after the redirect.

### The brief page

- **Who gets it.** With the setting on, a `GET` of an active link from a web browser answers `200` with a small HTML page in place of the `302`. A browser is a request whose `User-Agent` starts with `Mozilla/`, is not one `is_bot` recognises, and whose `Accept` asks for `text/html` (`hywarp_links::agent::is_browser`, fuzzed). Crawlers, link preview fetchers (they name themselves, or send no `Mozilla/` agent, as WhatsApp does), command line clients, requests without a user agent, programs that ask for no page, and every `HEAD` keep the plain `302`. Their clicks keep a row too, without a screen size
- **What the page does.** Its one script reports `screen.width` and `screen.height` with `navigator.sendBeacon` and calls `location.replace` in the same tick: it never waits for the report. `<noscript>` holds a zero-second refresh, a one-second refresh stands outside it for a browser that blocks the script, and a "Continue to this address" link, which shows after half a second, is there for a browser that honours none of them. So the page adds one round trip and never more than a second
- **Never an open redirect or a script sink.** The destination is written only as HTML-escaped attribute values and text. The script is a constant: it reads the destination back from the link's `href`, so no part of a destination is ever written into script. The Content Security Policy is `default-src 'none'; script-src 'sha256-...'` with the hash of that constant (a test recomputes it), `style-src 'unsafe-inline'`, `connect-src 'self'`, no base, form or frame. A destination that is not `http://` or `https://` gets no page (stored targets always are, by `check_target`; a row changed by hand falls back to the `302` it got before). Tests feed it a destination with quotes, `</script>`, `</noscript>`, `javascript:` and a second `url=`
- **Headers.** `Cache-Control: no-store`, `noindex`, the policy above, and the security headers every answer gets
- **The referrer changes.** With a `302` the destination sees the page the visitor came from. Through the brief page it sees the origin of the short link host (`Referrer-Policy: strict-origin-when-cross-origin`, the default of every answer): never the slug, and no longer the site the visitor came from. That site's host is still counted in the statistics. `no-referrer` was the alternative; the origin was kept because it tells a destination's own analytics that the visit came through its short links
- **Priority.** Expired, disabled, taken-down and blocked links answer their `410`, unknown slugs their `404` and `/{slug}+` its preview before any of this, unchanged
- **Mobile-only links** ([ADR 0021](0021-mobile-only-links.md)). The QR page shown to a desktop or a program is not a click: no counter, no row, no brief page, as ADR 0021 decided. A phone or tablet that follows a mobile-only link is a click like any other and gets the brief page when it is a browser. The brief page of such a link carries the same `Vary`

### The screen report

- `POST /api/v1/visits/screen` with `{"t": token, "w": width, "h": height}`, at most 128 bytes, of any content type (a beacon sends plain text). It is the one route besides redirects that the short host answers ([ADR 0014](0014-short-link-domain.md)), since the page is served there
- **The token** is 16 random bytes, made per brief page, in the page only. The row keeps its SHA-256. A report writes the two numbers into the row with that hash, clears the hash, and so works once; it works for 300 seconds after the click
- **Validation.** The token must have the shape of one, each side must be 1 to 16384, unknown fields are refused: `400`. The parser has the `screen_reports` fuzz target
- **Rate limit.** 60 reports per address per minute, refused ones included: `429`
- **The answer tells nothing.** A well-formed report answers `204` whether its token was good, used, expired or invented. The write happens later on the click queue, behind the click it belongs to, so it always finds its row and a flood of reports holds one database connection at most
- **No CSRF token and no session.** All a report can change is two numbers of the one row whose secret it carries. A forged report from another site would need the token

### Device, system and browser

`hywarp_links::agent::classify` reads them from the first 512 characters of the user agent with three small tables, table tests and the `agents` fuzz target. No parser crate: the known ones carry large rule files and regular expression engines for a precision the page does not need.

- **Phone or tablet at all** is what `hywarp_links::is_mobile` says of the agent, the rule of ADR 0021, so analytics and mobile-only links never disagree. A tablet is then told from a phone by `iPad`, `Tablet`, `Kindle`, `Silk`, or Android without `Mobile`. The row is classified from the user agent alone, without the `Sec-CH-UA-Mobile` hint the redirect also reads
- **Desktop** is anything else on Windows, macOS, Linux or ChromeOS; the rest is `other`. A program is never a phone
- An iPad in its default mode sends a Mac's agent and counts as a desktop, as in ADR 0021

### Unique visitors

A visitor is a distinct pair of address and user agent among the clicks by people in the chosen range. Bots are left out.

- **Counts too many** when one person changes network (a phone moving between Wi-Fi and mobile data, a provider that rotates addresses), uses two browsers or devices, or updates the browser
- **Counts too few** when several people share an address and the same browser version: an office or a household behind one router, a mobile carrier's shared addresses
- It is an estimate to compare links and weeks by, and the page says what it counts. No cookie or stored identifier was added to sharpen it

### Country and city

- **The file.** An MMDB database with the GeoLite2 layout (`country.iso_code`, `city.names.en`): MaxMind GeoLite2 City or Country, DB-IP Lite City or Country. The administrator downloads it and keeps it current; HyWarp ships none and fetches none
- **Opened at start, into memory.** A file that is missing or is no MMDB database stops the start with a message naming it, and `config check` reports the same. A warning was the alternative; an administrator who named a file expects places, and a silent empty section would be found weeks later. A country database takes a few megabytes of memory, a city database a hundred or more
- **Lookups** happen on the click queue, in memory, after the redirect was answered. An address the database does not know, a record it cannot decode or an IPv6 address in an IPv4 database is no place, never an error. A country code is kept only as two ASCII letters, a city name without control characters and at most 100 characters
- **Without the file** nothing about place is kept, and the page hides the section
- **The crate.** `maxminddb` 0.33 (ISC, by MaxMind's own maintainer), with default features only: no memory mapping, which would need `unsafe` in our code. It brings one new crate besides itself, `ipnetwork` (MIT or Apache-2.0); `memchr`, `serde` and `thiserror` were in the tree. Both licences are on the `deny.toml` list, neither has an advisory, and both are `cargo vet` exemptions like most of the tree. The crate itself has `unsafe` in its decoder: unchecked slice reads behind explicit bounds checks, and an unchecked UTF-8 conversion of bytes it has just checked to be ASCII. It is fuzzed upstream, and the file it reads is one the administrator chose, not visitor input. Writing our own reader was the alternative and would have met `unsafe_code = "forbid"` to the letter; a second implementation of a binary format, maintained here, looked like the larger risk

### The write path

- **On the click queue of ADR 0013.** The redirect or the brief page is answered first; the click then waits in the same bounded queue, and the one worker writes the counter and then the row. Classifying the agent and looking up the place happen in the worker. A row that cannot be written counts in `hywarp_clicks_lost_total` and never changes an answer
- **Memory.** A queued click now carries the user agent, so a full queue is about a megabyte instead of a hundred kilobytes
- **A cap per link and day.** A link keeps at most 10 000 rows per UTC day, checked in the insert itself. Further clicks that day are still counted by ADR 0013 and leave no row, so a flood of one link cannot grow the table without bound. The breakdowns of a link that passes the cap describe the first 10 000 clicks of each day
- **Addresses never reach the log.** Nothing here logs an address, a user agent or a token; a test reads the log of a click, a report and an export to hold that

### Retention

- The hourly sweep that removes expired sessions also deletes click rows older than `ANALYTICS_RETENTION_DAYS`, for good. It runs with the setting off too, so rows kept before it was turned off still reach their end
- The daily counters of ADR 0013 are never deleted, so totals and the chart survive the rows
- Turning the setting off stops new rows and hides the kept ones from the API at once; they are deleted as they age. To be rid of them sooner, set `ANALYTICS_RETENTION_DAYS=1`

### Why click rows are not soft deleted and have no history

ADR 0013 argued that counters are events, not records ([ADR 0009](0009-record-keeping.md)). Click rows are events more plainly still: one per visit, written once, never edited by a person. The one later write, the screen size, completes the event and comes from the visitor's own browser. A soft delete would keep exactly the personal data the retention promises to remove, and a history table would keep it twice. So `link_visits` has no `deleted_at`, no authors and no history, and its rows are removed for good.

- **A deleted link** keeps its rows until they age out, as it keeps its counters; its members can still read them, and a restored link continues. Links are only ever soft deleted, so there is no moment at which rows would have to follow a link out
- **A deleted workspace** puts its links' analytics out of reach, as it does their statistics, and the rows age out
- **A deleted user** changes nothing: rows describe visitors, not accounts
- No foreign key, like `link_clicks`

### Who reads it

- `GET /api/v1/links/{id}/analytics`, `/clicks` and `/clicks.csv` answer every member of the link's workspace, viewers too, as the statistics do. Everyone else gets `404`, a site admin without membership included ([ADR 0011](0011-organizations.md))
- The CSV export holds the newest 50 000 rows of the range, guards formula cells like the links export ([ADR 0018](0018-csv-import-export.md)), and writes a `link.clicks_exported` audit event with who asked
- The dashboard shows it on a page of its own, `/links/{id}/analytics`, in place of the statistics dialog. With the setting off the page shows the counters and says how the rest is turned on

## Consequences

- An installation that turns this on processes personal data and needs a privacy notice that says so and a retention it can defend. docs/DEPLOYMENT.md says this in plain words. The default installation still keeps nothing about visitors
- Every redirect to a browser costs one more round trip, and a visitor without scripts waits for a refresh. On one machine over loopback the server answered the page as fast as the `302` (a median of about 2 ms each over 300 requests), and headless Chrome reached the destination through the page in the same time as through the `302`, within the noise of the measurement. Over a real network the cost is the extra request: one round trip to the short link host
- Destinations no longer see the site a visitor came from, only the short link host
- A link preview fetcher that sends a full browser agent and asks for `text/html` gets the brief page and shows its title, "Opening the link", in place of the destination's preview. The known ones name themselves and keep the `302`
- A wrong `BEHIND_PROXY` setting stores the proxy's address for every click, and makes the report limit one bucket for everybody. The deployment guide says to check it first
- Viewers of a workspace see visitor addresses. A role that sees the counts without the rows would be a new decision
- There is no tool to erase one visitor's rows on request before they age out; an administrator would do it in SQL
- `GET /api/v1/links/{id}/stats` is unchanged and stays for scripts

## Amendment, 2026-12-01: a world map of the clicks

The owner asked for a zoomable world map of where links are clicked.

- **What it shows.** Countries shaded by the clicks by people in the range, on a logarithmic scale of five bronze shades, so one busy country does not leave the rest in the palest shade, with a legend of the counts each shade stands for and a neutral fill for countries without clicks. Cities are dots sized by area when the city rows carry a latitude and a longitude (optional `lat` and `lon`); without them the map draws no dots. Bots are left out, as in the breakdowns: the server counts countries for people only, so the map offers no switch to bots
- **Where.** On a link's analytics page, under the headline figures, beside the lists of countries and cities, which carry the same numbers in words. On the dashboard, for the whole workspace, from `countries` of `GET /api/v1/workspaces/{id}/summary`, a read-only answer with the same membership checks, present only with detailed analytics and a GeoIP database
- **The link page's map shades the countries the analytics answer lists**, the ten with the most clicks; the dashboard's every country with a click
- **Shapes.** Natural Earth's Admin 0 countries at 1:110m (public domain), as the TopoJSON of the world-atlas package (ISC), rewritten once to key each country by its ISO 3166-1 alpha-2 code, the code the API answers, and without Antarctica: `frontend/src/assets/world/countries-110m.json`, 37 KB gzipped. Kosovo, which Natural Earth gives no numeric code, is keyed `XK` as GeoIP databases name it; Northern Cyprus and Somaliland have no code and draw as countries without clicks. Countries too small for this scale (Singapore, Malta, most island states) are listed under the map with their clicks rather than dropped
- **Libraries.** `d3-geo` (the Natural Earth projection and the paths), `d3-zoom` and `d3-selection` (wheel, drag and pinch), `topojson-client` (the shapes), all ISC, small and long established. The map and its shapes load only with the first page that shows one
- **Use.** Wheel, pinch and drag zoom and pan it, as do the buttons beside it (zoom in, zoom out, the whole world). Focused, the arrow keys pan it and plus and minus zoom it. Countries with clicks and city dots take the keyboard focus and name themselves with their count; hovering or focusing one writes its name and count under the map, announced politely. Nothing animates, so reduced motion needs no case of its own. The colours are mixed from `--primary`, `--card` and `--muted-foreground` with `color-mix`, so both themes follow and no token was added
