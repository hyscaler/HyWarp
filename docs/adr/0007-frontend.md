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
