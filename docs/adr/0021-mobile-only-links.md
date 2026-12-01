# 0021: Mobile-only links

- Status: Accepted
- Date: 2026-11-30

## Context

Some links only make sense on a phone or tablet: an app store page, a deep link into an app, a payment or check-in flow built for a camera and a touch screen. Opened on a desktop they land on a page that cannot be used, and the visitor has no easy way to carry the address over to the phone. The owner asked for a link that, on a desktop, shows a QR code of itself instead of redirecting.

## Decision

- **One flag per link.** `mobile_only`, off by default, set when creating or editing. A `BIGINT NOT NULL DEFAULT 0` column on `links` and `links_history` (migration 0012, both engines), read through `hywarp_db::Flag`, since booleans are stored as `0` and `1` ([ADR 0004](0004-portable-sql.md)). Every version of a link keeps it ([ADR 0009](0009-record-keeping.md))
- **Phones and tablets are redirected as before.** Same `302`, same click, same metric
- **Everything else gets a page with the QR code of the short address.** `200`, served by Rust like the `410` page: the code as inline SVG from the generator the dashboard uses, the short address (`SHORT_URL`, else `PUBLIC_URL`, then the slug) as selectable text, and a line saying to open it on a phone or tablet. It never shows the destination or the link's title, has no link, button or script, and offers no way to continue on this device. The code is black on a white tile in light and dark alike, so a camera reads it
- **The device is read on the server, from two request headers**, by the pure function `hywarp_links::is_mobile`, which has table tests and the `devices` fuzz target:
  1. No `User-Agent`, or one `is_bot` recognises (crawlers, link preview fetchers, command line clients), is not mobile, whatever else it sends
  2. Otherwise `Sec-CH-UA-Mobile: ?1` is mobile. Chromium browsers send this hint with every request over HTTPS
  3. Otherwise the `User-Agent` decides: Android, iPhone, iPad, iPod, or a browser that calls itself mobile or a tablet (`Mobile`, `Tablet`, Opera Mini, BlackBerry, Kindle, Silk)
- **`Sec-CH-UA-Mobile: ?0` settles nothing.** Chrome on an Android tablet sends `?0`, and the owner wants tablets redirected, so only `?1` is taken from the hint and the agent is still read after a `?0`
- **Programs and unknown clients get the QR page, never the destination.** A mobile-only link must not hand its destination to anything that is not a phone or tablet. Link preview bots copy phone agents (Googlebot's smartphone agent names Android, chat apps name iPhone), so the bot check comes first and wins over both the hint and the phone markers. The page carries `noindex`, and a preview bot unfurls it as "Open this link on a phone or tablet", with no title or destination of the link
- **The other answers keep their priority.** An expired, disabled, taken-down or blocked link answers its `410` before the device is looked at, for phones too ([ADR 0015](0015-link-expiry.md), [ADR 0016](0016-abuse-controls.md)); an unknown slug its `404`. Those answers do not depend on the device
- **The preview follows the same rule.** `/{slug}+` of a mobile-only link shows a phone its preview page as for any link, and shows everything else the QR page. Otherwise adding `+` on a desktop would reveal the destination the flag exists to hold back
- **A QR page view is not counted.** No click, and `hywarp_redirects_total` does not move: nobody was sent anywhere. The scan that follows is an ordinary click from a phone, counted once. A second counter was left out: it would count desktops and bots together, and nobody asked for the number
- **Caching.** Redirects and pages were `Cache-Control: no-store` already, which alone keeps a compliant cache from storing either answer. Every answer of an active mobile-only link, the redirect, the QR page and the preview, also carries `Vary: Sec-CH-UA-Mobile, User-Agent`, so a proxy that stores it anyway does not serve a phone's redirect to a desktop or the QR page to a phone. Other links do not vary by device and send no `Vary`
- **Headers of the page.** `Cache-Control: no-store`, `Referrer-Policy: no-referrer` and the preview page's Content Security Policy (`default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`). An inline SVG needs no image source
- **Everywhere a link's fields go.** `mobile_only` is in the link JSON, accepted by create and update (left out, it stays as it is), kept in each history version, and a column of the CSV export and import ([ADR 0018](0018-csv-import-export.md)): the last column, after `tags`, read like `disabled`, so files read by position keep their columns and a file without it imports as before. A change is a `link.updated` audit event like any other field
- **Dashboard.** A switch in the options step of the link wizard, a "Mobile only" marker in the links table, and a column in the history

## Consequences

- **It is a convenience, not an access control.** Both headers are whatever the client says. Anyone can send a phone's `User-Agent` from a desktop, or ask the destination's own server. The flag keeps ordinary desktop visitors and well-behaved bots from the destination; it does not keep a secret. docs/SECURITY_MODEL.md says so
- **An iPad in its default mode sees the QR page.** Since iPadOS 13, Safari on an iPad asks for desktop sites and sends a Mac's `User-Agent`, with no client hint, so the server cannot tell it from a Mac. Scanning the code with the same iPad's camera does not help either; switching Safari to "Request Mobile Website" does. Android tablets that ask for desktop sites are in the same position
- **Android televisions and e-readers count as mobile**, since their agents name Android or Kindle
- **Over plain HTTP there is no client hint**, so only the `User-Agent` is read. Its phone markers are stable, including in Chrome's reduced agent, which still says `Android` and `Mobile`
- A new phone browser whose agent matches none of the markers and sends no hint would see the QR page until a marker is added: a visible failure, on the side of not leaking the destination
- The redirect stays one query: the lookup that finds the target also returns the flag

## Amendment, 2026-12-01: a centred page with a Copy button

The owner asked for the QR code centred and the address copyable.

- The card sits in the middle of the window, across and, on a window taller than the card, down. The code and the address are centred in it, under the HyWarp mark (the shapes of `frontend/src/assets/logo.tsx`, inline, hidden from screen readers), light or dark as the visitor's system is set
- The address is selectable text, selected whole with one click, beside a Copy button that copies it and says "Copied" for two seconds. A status line announces "Address copied" to screen readers, or that copying is not allowed
- The page now has one script, a constant in `crates/hywarp-http/src/phone.rs` that reads the address back from the page, so no part of a link is ever written into script. The Content Security Policy allows it by its SHA-256 alone (`script-src 'sha256-...'`, and still `default-src 'none'`); a test computes the hash of the script and checks the policy carries it. The script loads nothing and sends nothing
- The button is `hidden` in the markup and the script shows it only where the browser has a clipboard, so without scripts, or over plain HTTP where browsers give no clipboard, the page shows the code and the address and no dead button
- The page still never shows the destination or the link's title, has no link to follow and counts no click
