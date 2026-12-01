# 0022: Detailed analytics, as an opt-in

- Status: Accepted
- Date: 2026-11-30
- Amends: [ADR 0013](0013-click-statistics.md)
- Amended: 2026-12-01, three times (sections below); the last one keeps the screen size to visitors outside Europe, honours privacy signals and blanks addresses and user agents before the rows end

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

## Amendment, 2026-12-01: nobody is shown an address, and the GeoIP database is downloaded

### Context

The owner decided that users must not be able to dump visitors' IP addresses, only see analytics on location and the like. Until now every member of a workspace, viewers included, read each click's full address and user agent in the "Recent clicks" table and the CSV export. The owner also asked for DB-IP Lite to be downloaded at run time and kept current, in place of a file the administrator fetches, and for a world map of clicks by city.

### Decision

**No route, page or export answers a visitor's address or user agent.** Not to Viewers, Members, Admins, Owners or site admins. The fields are gone from the answers of `/clicks` and `/clicks.csv` and from the query that reads click rows, not hidden by the page: no query of the application reads either column back except to count visitors. A test signs in as each organization role and as a site admin who is a member, fetches the analytics, a page of clicks, the CSV and the statistics, and searches each body as text for every address and user agent it clicked with, whole and in part, and for any field that would carry one.

- Addresses and user agents are still stored. Unique visitors are counted from them, retention still deletes them, and the installation's operator can read them in the database. So an installation with detailed analytics on still needs a privacy notice; DEPLOYMENT.md says so
- The breakdowns stay as they were: clicks over time, people and bots, unique visitors, referrers, devices, systems, browsers, screen sizes, countries and cities
- The recent clicks table and the CSV keep time, device, system, browser, referrer host, bot flag, screen size, country and city

**Can a row still single a person out?** On a link with few clicks, yes, by inference: whoever sent a link to one person can find that person's click by its time and learn their city, device and screen size. The breakdowns of the same range already show as much (one city with one click, one screen size), so hiding a row's city or rounding its time would not take that away; it would take a cap on every breakdown as well, and the counts of a small link would stop adding up. Without the address and the user agent a row can no longer be joined to anything outside HyWarp except by that kind of guess. So times stay exact to the second and cities are shown as they are. A minimum number of clicks per city (three, folded into the country) was considered for the map and not applied, for the same reason: the city of each single click is in the table next to it.

**Erasing one visitor.** `hywarp admin erase-visitor --address <ip>` deletes every click row with that address, on every link, for an operator answering an erasure request. It follows `admin reset-password`: it refuses root, reads the installation's configuration, refuses what is not an IPv4 or IPv6 address before opening the database, and compares in the stored form, so `2001:DB8:0::1` finds `2001:db8::1`. An IPv4 address is also looked for as a dual-stack socket writes it (`::ffff:203.0.113.5`), and such an address given is looked for in both forms too. It prints how many rows went. The daily counters stay, as with retention. It writes a `visitor.erased` audit event with no actor, no address and the count as its target (`click rows: 2`): an event naming the address would keep what was asked to be erased.

**Positions for a map.** Each click row now also keeps the latitude and longitude of its GeoIP record in tenths of a degree, rounded (`lat_tenths`, `lon_tenths`, migration 0018), about 10 km: never the database's own precision. The city breakdown of the analytics answer gives each city its `lat` and `lon` in degrees to one decimal when its rows have them, for the map on the page. They belong to the city, never to a click: `/clicks` and the CSV do not have them. A position is kept only when the record has both coordinates in range.

**DB-IP Lite, downloaded and refreshed.** With detailed analytics on and no `GEOIP_DATABASE`, the server downloads DB-IP's IP to City Lite database itself (`hywarp_http::geo_update`).

- **The file.** `https://download.db-ip.com/free/dbip-city-lite-YYYY-MM.mmdb.gz`, checked on db-ip.com on 2026-12-01: the November 2026 file is 60 MB compressed and 127 MB open, type `DBIP-City-Lite`, published on 1 November in the morning (UTC); the December file was not out yet early on 1 December. DB-IP offers no uncompressed MMDB, so the server fetches the `.gz` and decompresses it
- **When.** On start, in the background, and then once a day: this month's file, or last month's while this month's is not published; a month already on disk is not fetched again. A failure is retried after an hour, then two, four and so on, at most a day apart. The server never waits for it: it starts, redirects and keeps rows without places until a file is in place, and the analytics answer says `location_pending` so the page can say why
- **Where.** `data/geoip/` in the installation folder, created `0700`, files `0600`, one file per month named after it; the newest on disk is loaded at start, also in the background
- **Replaced atomically.** The answer is read through the outbound client of ADR 0010 and ADR 0020 (no redirect followed, 15 minutes at most, 256 MB at most), decompressed into `dbip-city-lite-YYYY-MM.mmdb.part` in the same folder (512 MB at most), opened as an MMDB database that must be of type `DBIP-City-Lite` with at least 100 000 search tree nodes, and only then renamed into place; other months' files are removed after. Any failure removes the temporary file and leaves the file and the database in use as they were
- **Swapped without blocking.** The database in use sits behind a `tokio::sync::RwLock<Option<Arc<Geo>>>`. A lookup takes the read lock only to clone the `Arc`, and a new file takes the write lock only to replace it, so the click worker never waits for a download or a decompression; those run off the async threads
- **HTTPS only.** The address is a constant in the code; no setting changes it. Tests point a field of `Runtime` at a local stand-in, as the CAPTCHA tests do
- **Turned off** with `GEOIP_DOWNLOAD=false`, for installations that must make no outbound calls. SECURITY_MODEL.md lists the connection under what leaves the installation
- **`GEOIP_DATABASE`** still names a file of the administrator's, and then nothing is downloaded. Such a file that cannot be read still stops the start, as decided above: the administrator named it and expects places. A downloaded file that cannot be used is only logged, since nobody chose it by hand and the next day's look tries again
- **Attribution.** DB-IP Lite is licensed under CC BY 4.0 and asks web applications for a link back to db-ip.com on pages that show its results. The analytics answer says `location_attribution: "db-ip"` whenever the database in use is DB-IP's (by its type, also for a DB-IP file named in `GEOIP_DATABASE`), and the page then shows "IP Geolocation by DB-IP" linking to https://db-ip.com. DEPLOYMENT.md and THIRD_PARTY.md name it
- **The gzip crate.** `flate2` with its pure Rust backend (`miniz_oxide`), already in the tree as a build dependency of `hywarp-web`: same version, already a `cargo vet` exemption at `safe-to-deploy`, MIT or Apache-2.0, no new crate. Fetching the uncompressed file was not possible

### Consequences

- The sentence above, "Viewers of a workspace see visitor addresses", no longer holds: nobody sees them through HyWarp. A workspace member who needs an address to act on abuse asks the operator
- "There is no tool to erase one visitor's rows on request" no longer holds: `hywarp admin erase-visitor`
- "HyWarp ships none and fetches none" no longer holds for a default installation with detailed analytics on: it fetches DB-IP's database from DB-IP once a month and looks once a day. It still sends nothing about visitors anywhere
- An installation with detailed analytics on keeps about 130 MB of city database in memory and twice that on disk for a moment while a new month replaces the old
- Rows kept before the first file was in place, or before this amendment, have no position, and some no place at all; they show without one

## Amendment, 2026-12-01: a world map of the clicks

The owner asked for a zoomable world map of where links are clicked.

- **What it shows.** Countries shaded by the clicks by people in the range, on a logarithmic scale of five bronze shades, so one busy country does not leave the rest in the palest shade, with a legend of the counts each shade stands for and a neutral fill for countries without clicks. Cities are dots sized by area when the city rows carry a latitude and a longitude (optional `lat` and `lon`); without them the map draws no dots. Bots are left out, as in the breakdowns: the server counts countries for people only, so the map offers no switch to bots
- **Where.** On a link's analytics page, under the headline figures, beside the lists of countries and cities, which carry the same numbers in words. On the dashboard, for the whole workspace, from `countries` of `GET /api/v1/workspaces/{id}/summary`, a read-only answer with the same membership checks, present only with detailed analytics and a GeoIP database
- **The link page's map shades every country with a click** (`countries_all` of the analytics answer; the list beside it keeps the ten with the most), as the dashboard's does
- **Shapes.** Natural Earth's Admin 0 countries at 1:110m (public domain), as the TopoJSON of the world-atlas package (ISC), rewritten once to key each country by its ISO 3166-1 alpha-2 code, the code the API answers, and without Antarctica: `frontend/src/assets/world/countries-110m.json`, 37 KB gzipped. Kosovo, which Natural Earth gives no numeric code, is keyed `XK` as GeoIP databases name it; Northern Cyprus and Somaliland have no code and draw as countries without clicks. Countries too small for this scale (Singapore, Malta, most island states) are listed under the map with their clicks rather than dropped
- **Libraries.** `d3-geo` (the Natural Earth projection and the paths), `d3-zoom` and `d3-selection` (wheel, drag and pinch), `topojson-client` (the shapes), all ISC, small and long established. The map and its shapes load only with the first page that shows one
- **Use.** Wheel, pinch and drag zoom and pan it, as do the buttons beside it (zoom in, zoom out, the whole world). Focused, the arrow keys pan it and plus and minus zoom it. Countries with clicks and city dots take the keyboard focus and name themselves with their count; hovering or focusing one writes its name and count under the map, announced politely. Nothing animates, so reduced motion needs no case of its own. The colours are mixed from `--primary`, `--card` and `--muted-foreground` with `color-mix`, so both themes follow and no token was added

## Amendment, 2026-12-01: running it lawfully in Europe

### Context

The owner wants hywarp.com to keep detailed analytics while staying within the GDPR and the EU ePrivacy Directive, and a privacy policy is being written that describes exactly what the server does. Three things fell short. The brief page runs a script that reads the screen size from the visitor's device, which Art. 5(3) of the ePrivacy Directive allows only with consent or when strictly necessary, and analytics is neither. Browsers that send a privacy signal were treated like any other. And the raw address and user agent of a click were kept as long as its row, though only unique visitors needed them.

### Decision

**The screen size only from outside Europe.** `ANALYTICS_SCREEN` decides who gets the brief page:

- `outside-europe`, the default. Before the page is chosen, the visitor's country is looked up in the GeoIP database in memory (no outbound call). A browser located in one of `SCREEN_CONSENT_COUNTRIES` (`hywarp_http::geo`) gets the plain `302` and its click keeps a row without a screen size. So does a browser whose place is unknown: no database yet (the download is still under way, or none is configured), no address, or an address the database does not know. Only a browser placed in a known country outside the list gets the page
- `everywhere`: every browser, as before this amendment. Only for an operator who has a consent basis of their own, such as a consent banner on the pages that carry the links; HyWarp asks for no consent itself
- `never`: no brief page at all; every click is the plain `302`
- **The list** is one constant with a test: the 27 member states of the EU, Iceland, Liechtenstein and Norway, the United Kingdom and Switzerland, as the owner named them. Also on it, as places GeoIP databases name apart from the state they belong to: the Aland Islands and France's outermost regions (French Guiana, Guadeloupe, Martinique, Mayotte, Reunion, Saint Martin), which are EU territory; Svalbard and Jan Mayen (Norway); and Gibraltar, Guernsey, Jersey and the Isle of Man, whose own data protection laws follow the GDPR. Adding a place costs a screen size there and nothing else, so doubt was settled towards the list
- **Cost.** The lookup decodes the country of the record alone. On DB-IP's November 2026 city database (127 MB in memory), a million lookups of random IPv4 addresses, each with the read lock and the `Arc` clone the redirect takes, averaged 0.76 microseconds, with a median of 0.68 and a 99th percentile of 1.9 microseconds (release build, one core of a build machine). The redirect itself takes about 2 ms over loopback, so the lookup is under a thousandth of it. Only browsers that would get the page are looked up; programs and `HEAD` never are
- A place is a guess from the address: a visitor from Germany on a VPN that exits in India gets the page. The rule follows where the address is, which is what the server can know without asking

**Privacy signals.** With `ANALYTICS_HONOUR_GPC` on (the default), a request with `Sec-GPC: 1` (Global Privacy Control) or `DNT: 1` (Do Not Track), compared after trimming spaces, is counted in the daily counters of ADR 0013 and nothing more: no click row, so no address, user agent, device, place, screen size or visitor key, and no brief page. It applies to every client, programs included: a header is a request, whoever sends it, and the counters still mark the click as a bot's when it looks like one. The answer is the same `302` any program gets. `ANALYTICS_HONOUR_GPC=false` treats the headers like any other. As a consequence the breakdowns and visitors describe the clicks without a signal, while the totals and the chart count every click.

**Raw identifiers end sooner than the row.** A click row is kept for `ANALYTICS_RETENTION_DAYS` (default 90) as before, but the hourly sweep blanks its `ip` and `user_agent` once it is older than `ANALYTICS_IDENTIFIER_DAYS` (default 30; 1 to the retention, and the retention itself when that is shorter). Device, system, browser, place, screen size and referrer host stay, so every breakdown and the clicks list answer as before.

**Unique visitors by a key of the day.** So that blanking changes no count, each new row keeps `visitor` (migration 0019): the SHA-256, in hex, of the day's secret, the address and the user agent. The secret is 32 random bytes per UTC day in `visitor_salts`, made by the first server that needs it and shared by every server of an installation through the database (of two made at once, the database keeps one and both servers use it), and cached in the click worker's memory. The sweep deletes a day's secret once the day after it is over too, so a click queued at midnight still finds it. After that no key of that day can be made again from an address and a user agent: the key tells clicks of one day apart and no longer leads back to a person.

- **What is counted.** A visitor is a distinct key of the day among people's clicks, and the visitors of a range are the sum over its days: the same person on three days counts three times. Before this amendment a person counted once in a range of any length. A key per range would need one secret for the whole range, which is the long-lived identifier this amendment avoids; one key a day is what Plausible and similar tools count, and the count of a day, a week or a month no longer changes when the identifiers are blanked
- **Rows kept before the migration** have no key. They are counted by their address and user agent, per day, while they have them; once blanked, the rows of one day without a key count as one visitor. They reach the end of their retention within 90 days of the upgrade by default, so the approximation ends by itself
- The trade-offs of the address and user agent (a phone changing network counts twice, a household behind one router once) hold for the key as they did for the pair
- Without a secret (randomness or the database failing) a row is not written and counts as a lost click, as any row that cannot be written; the counter is written first, so the total is right

**Erasing one visitor.** `hywarp admin erase-visitor` still deletes the rows whose `ip` matches. Rows older than `ANALYTICS_IDENTIFIER_DAYS` have none and are not found: they hold no address, user agent or key that can be made again, so for those clicks there is nothing left that the server can tie to the person asking. The command's answer says so after the count ("Clicks older than 30 days keep no address, so none of them can be found by one."), and an answer to the person can say the same: rows from the last `ANALYTICS_IDENTIFIER_DAYS` days were erased, older ones keep no address.

**`hywarp config check`** ends with a `Privacy:` block of these settings and the audit log's ([ADR 0028](0028-audit-retention.md)), worded so an operator can paste it into a policy.

### Consequences

- With the defaults, a visitor in the EEA, the UK or Switzerland is never asked for anything by their browser: no script runs for analytics, and the click is the plain `302`. Only the request the browser sends anyway is read
- Without a GeoIP database nobody gets the brief page under the default, so a new installation reads no screen size until its first DB-IP download is in place
- "Every redirect to a browser costs one more round trip" now holds for browsers outside Europe only
- Unique visitors mean visitor-days. The page and the API say what is counted
- docs/DEPLOYMENT.md, "Running it under the GDPR", says what these settings do and what an operator still has to do

## Amendment, 2026-12-01: MaxMind GeoLite2 City with a license key

The owner asked whether a MaxMind license key could make the server download MaxMind's database itself, as it does DB-IP's.

### Decision

**Two settings, both or neither.** `MAXMIND_ACCOUNT_ID` (digits) and `MAXMIND_LICENSE_KEY` (a `Secret`: never logged, `***` in `hywarp config check`, kept out of every error message). With both, detailed analytics on and no `GEOIP_DATABASE`, the server downloads GeoLite2 City instead of DB-IP Lite (`hywarp_http::geo_maxmind`), on the same schedule: a look on start and once a day, retries after an hour, doubling, at most a day apart. `GEOIP_DOWNLOAD=false` still turns every download off, and `GEOIP_DATABASE` still wins. Without the settings nothing changed.

**The download, as MaxMind documents it** ([Updating GeoIP and GeoLite Databases](https://dev.maxmind.com/geoip/updating-databases), checked on 2026-12-01, and MaxMind's own `geoipupdate` client, which uses the same `/geoip/databases/{edition}/download?suffix=tar.gz` path):

- `https://download.maxmind.com/geoip/databases/GeoLite2-City/download?suffix=tar.gz.sha256` and `?suffix=tar.gz`, with the account ID and license key in HTTP basic authentication. Each answers with a redirect to a presigned URL on `mm-prod-geoip-databases.a2649acb697e2c09b632799562c076f2.r2.cloudflarestorage.com`, the host MaxMind's page names
- The checksum file is asked for first; the archive is fetched only when the checksum differs from the one stored beside the database (`GeoLite2-City.sha256`) or no database is in use. MaxMind publishes about twice a week, and a GeoLite account may download 30 files a day, so a day's look asks for the checksum file, and for the archive only after a release. `Last-Modified` from a `HEAD` was the alternative; the checksum also verifies the archive, so it does both jobs
- The archive must match the checksum. It is a `.tar.gz` of one dated folder, `GeoLite2-City_YYYYMMDD/`, holding `GeoLite2-City.mmdb` and text files (licence, copyright, readme)

**The one redirect.** The outbound client of ADR 0010 and ADR 0020 follows no redirect. `outbound::fetch_via` makes the one exception: one redirect, to an absolute address whose scheme, host and port equal the expected origin exactly, with only the `User-Agent` on the second request, so the credentials never leave for the storage host. The origin is a constant; tests point a field of `Runtime` at a local stand-in. Errors name the redirect's host, never the signed address's path or query.

**The archive reader.** `geo_archive::geolite2_city_from_tar` reads the few tar headers needed itself rather than adding a crate: the `tar` crate is widely used but brings `unsafe` code, file system extraction this needs none of, and a new `cargo vet` exemption. The reader takes 512-byte headers, checks each header's checksum, accepts regular files and the folder entry, skips pax headers, and refuses everything else: a second folder or one not named `GeoLite2-City_` and eight digits, a deeper path, `..`, an absolute path, a hidden or oddly named file, links, devices, GNU long names, POSIX split names and sizes in base 256. Only `GeoLite2-City.mmdb` is written, at most 512 MB, to the temporary file the caller opened; no name from the archive becomes a path. Decompression reads at most the cap and 1 MB more. It has the `geoip_archive` fuzz target. The SHA-256 is `sha2` and the encodings `data-encoding`, both already in the tree: no new crate.

**Installed as DB-IP's.** The database is written to `GeoLite2-City.mmdb.part`, opened as an MMDB database that must be of type `GeoLite2-City` with at least 100 000 nodes, and renamed to `GeoLite2-City.mmdb`; then the checksum is stored and DB-IP's files are removed. The stored checksum is removed before the rename, so a failure in between leads to a fresh download, not to a file that looks current.

**Errors.** A `401` is logged as "MaxMind refused the account ID or license key" once per attempt, a `429` as "MaxMind's daily download limit is reached", anything else with its status; each counts as a failure and backs off. The server keeps running with the file it has, or none.

**What the GeoLite End User License Agreement asks** ([the agreement](https://www.maxmind.com/en/geolite2/eula), dated 12 February 2026, read on 2026-12-01). Each operator accepts it when creating the account; HyWarp does not accept it for them, and DEPLOYMENT.md says so.

- *Attribution* (section 3): "This product includes GeoLite Data created by MaxMind, available from https://www.maxmind.com." `Geo::attribution` answers `maxmind` for a database whose metadata type starts with `GeoLite`, `db-ip` for `DBIP-`, else nothing, so the analytics answer's `location_attribution` names whichever database is loaded, also one named in `GEOIP_DATABASE`, and the page shows that line with a link in place of the DB-IP credit
- *Updates* (section 6.3): use updated releases promptly and destroy old ones within 30 days of a newer release. The daily look replaces the file within a day of a release. A GeoLite2 file built (metadata `build_epoch`) more than 30 days ago is taken out of use and deleted at the next look, whether or not a newer one could be fetched: since MaxMind releases twice a week, such a file has been superseded for close to 30 days. A GeoLite2 file left in `data/geoip/` after the account is removed from `.env` is deleted at DB-IP's next look
- *Identifying people* (section 5): not to be used to identify a person, household or street address. HyWarp keeps a city and a position rounded to a tenth of a degree, and shows no address to anyone (the amendment on addresses above)

### Consequences

- An installation with a MaxMind account makes outbound HTTPS calls to `download.maxmind.com` and MaxMind's storage host, and holds a credential in `.env`. SECURITY_MODEL.md lists both
- If MaxMind moves its storage to another host, downloads fail with a message naming the host until HyWarp is updated; widening the allowed redirect was refused
- When downloads keep failing for 30 days, places stop being kept until one succeeds
- The live download was built against MaxMind's documentation and tested against a local stand-in only, with no real account
