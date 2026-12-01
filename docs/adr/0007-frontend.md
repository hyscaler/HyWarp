# 0007: shadcn-admin frontend, embedded

- Status: Accepted
- Date: 2026-11-15

## Context

NetTantra builds dashboards on the shadcn-admin template. The binary must serve its own interface without a separate web server or Node at run time.

## Decision

- `frontend/` is derived from shadcn-admin (MIT), with the stone base color: Vite, React, TypeScript, TanStack Router and Query, Zustand, Tailwind CSS v4, shadcn/ui
- `npm run build` output is embedded into the binary by `hywarp-web`'s build script, gzipped, with ETags; the server serves it on the same origin as the API, so cookies need no CORS
- No inline scripts, so the Content Security Policy can forbid them
- `docs/API.md` is the contract; the API client handles CSRF tokens and problem documents in one place

## Consequences

- Releases need Node at build time only
- A frontend change needs a rebuild of the binary to ship

## Amendment, 2026-11-29: contrast colours

The owner approved three colour changes after an accessibility pass. Ratios are WCAG contrast, computed from the OKLCH values.

- `--input` is the border of a control, so it needs 3:1 against the surface it sits on. Light: `oklch(0.66 0.01 56)`, 3.12:1 on white (was 1.26:1). Dark: `oklch(1 0 0 / 35%)`, 3.14:1 on the page background and 3.23:1 on a card (was 1.48:1 and 1.58:1)
- `--input-fill` is new: the tint a control's background takes (`dark:bg-input-fill/30` on inputs, selects, outline buttons, the radio group and the code input). It holds the old `--input` values (light `oklch(0.923 0.003 48.717)`, dark `oklch(1 0 0 / 15%)`), so fills look as before. The switch's off track keeps `--input`, since the track is its only visible edge
- Light `--ring` and `--sidebar-ring`: `oklch(0.62 0.11 62)`, 3.44:1 on a highlighted menu item (was 2.93:1), 3.75:1 on white and 3.59:1 on the sidebar. It is the same bronze, a little deeper
- Light `--muted-foreground`: `oklch(0.54 0.013 58.071)`, 4.66:1 on `--muted` (was 4.41:1) and 5.08:1 on white. The preview and `410` pages use the same value
- A control border on the sidebar surface measures 2.99:1 in light mode, just under 3:1; no control sits there today

Buttons are also at least 44 px tall (icon buttons 44 px wide) when the pointer is coarse, set once in the shared button component with the `pointer-coarse:` variant.

## Amendment, 2026-11-30: brand panels and the mark

- The home page's first screen, its "Host it yourself" panel and the brand panel of the signed-out pages are dark stone in both themes. They carry the `dark` class, so everything inside takes the dark palette of `colors.css`: no token was added, and the contrast pairs are the ones already checked for the dark theme
- The bronze light and the bent lanes behind those panels (`frontend/src/components/brand/warp.tsx`) are drawn from `--primary` with `color-mix`, as decoration behind the content, hidden from screen readers. Text never sits on the strongest part of the light: at its peak the mix is 22% bronze over the dark background, and the foreground and muted foreground keep more than 4.5:1 there
- The theme switch stays outside those panels: inside one its icon would always show the dark state
- The mark (`frontend/src/assets/logo.tsx`) is a tile in `--primary` with the letter in `--primary-foreground`, the pair the primary button uses. The favicons are separate files, so they carry the same colours as sRGB values: `#8d5321` and `#fafaf9` for light browser chrome, `#dfa360` and `#1c1917` for dark
- The sample QR code in the product picture is black on white in both themes, as a printed code is
- No web font, image or script comes from another host; the pictures are SVG and CSS in the code

## Amendment, 2026-12-01: list pages, dashboard and wizard

A design pass on the signed-in pages, at the owner's request ("not buttony", "ultra modern", a dashboard "with stats, recent links").

- **One list pattern** (`frontend/src/components/list/`): a toolbar with a search that runs as you type (300 ms after the last key, no Search button), compact filters, the page's one primary action and a "More actions" menu for the rest; a table with one frame, a muted header and hairlines between rows; actions of a row in its menu; times as "3 hours ago" with the exact time on hover and keyboard focus; a quiet pager that says which rows show. Below the `md` breakpoint each row becomes a stacked card, its first cell on top with the row's menu beside it and each other cell under its label, so no list scrolls sideways on a phone. The cells keep explicit table roles, so screen readers still read a table
- Lists the server sends whole (API tokens, blocked hosts, takedowns) are searched in the browser. Users, the audit log, invitations and activity have no search: their APIs take none
- **The short link motif.** A short link is written the way the home page draws it, the host muted and the slug in `--primary`
- **Dark stone panels** (the `dark` class and the bronze light of `warp.tsx`, as in the 2026-11-30 amendment) open the dashboard, carry the link wizard's preview and the page after creating a link. The same contrast pairs apply; no token was added
- The headline change on the dashboard ("24% more than the 30 days before") is text with an arrow icon, never colour alone
