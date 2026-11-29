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
