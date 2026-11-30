# HyWarp frontend

The web interface of HyWarp: a single-page app (Vite, React, TypeScript, TanStack Router and Query, Zustand, Tailwind CSS v4, shadcn/ui with the stone base color). It is built into `dist/`, which the Rust server embeds in its binary and serves on the same origin as the API.

It is derived from [shadcn-admin](https://github.com/satnaing/shadcn-admin) (MIT, see `LICENSE`), with the demo pages, Clerk and fake data removed.

## What is in it

- First-run installation wizard at `/installation/step-1` to `/installation/step-5`. While the server reports `setup_required`, every page leads there
- Home page at `/` (`src/features/landing`), the same on every installation
- Sign-in with an optional TOTP second step (`/sign-in`, `/otp`)
- Signed-out pages share `src/features/auth/auth-layout.tsx`: the brand panel beside the form, or a brand bar above it on a narrow screen. The mark is `src/assets/logo.tsx`; the product picture and the background are in `src/components/brand/`
- Dashboard, user management for admins (`/users`), and settings for profile, security (password, two-factor authentication) and appearance
- Error pages: `/401`, `/403`, `/404`, `/500`, `/503`

The HTTP contract is `../docs/API.md`. All requests go through `src/api/client.ts`: same-origin `fetch`, JSON, the CSRF token kept in memory and sent as `X-CSRF-Token` on unsafe methods, and RFC 7807 problems turned into `ApiError`.

The display name lives in `src/config/app.ts` (`APP_NAME`); the lowercase `hywarp` identifier is used for cookie names, including in `public/theme-init.js`, and for the page title in `index.html`.

## Scripts

| Script                  | What it does                                                                                 |
| ----------------------- | -------------------------------------------------------------------------------------------- |
| `npm run dev`           | Vite dev server; `/api`, `/healthz` and `/readyz` are proxied to `http://127.0.0.1:8080`     |
| `npm run build`         | Type-checks and builds `dist/` (hashed files in `dist/assets/`)                              |
| `npm run test`          | Vitest with jsdom                                                                            |
| `npm run test:coverage` | Tests with v8 coverage; `src/api`, `src/lib`, `src/stores` and `src/hooks` must stay at 100% |
| `npm run lint`          | ESLint, zero warnings allowed                                                                |
| `npm run typecheck`     | `tsc -b`                                                                                     |
| `npm run format:check`  | Prettier check (`npm run format` writes)                                                     |

Use `npm ci` to install; `package-lock.json` is committed.

## How the Rust build uses it

Build the frontend first (`npm ci && npm run build`); the server crate then embeds `frontend/dist/` into its binary at compile time. The server answers `/api/v1/*` itself and serves every other path from the embedded files, falling back to `index.html` so client-side routes work on reload.

The server sends `Content-Security-Policy` with `script-src 'self'`, so the built `index.html` must not contain inline scripts. The theme is applied before the app renders by `public/theme-init.js`, loaded with `<script src>`. No fonts or scripts come from a CDN; the app uses the system font stack.
