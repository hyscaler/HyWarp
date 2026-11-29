# 0014: An optional separate short-link domain

- Status: Accepted
- Date: 2026-11-28

## Context

Short links are most useful on a short domain, while the dashboard and API live on the application's own address. Serving both from one host puts the session cookie, the dashboard and the API on every domain that shares links, and any page there can be a phishing surface that looks like the application.

## Decision

- **`SHORT_URL`** (optional) is validated like `PUBLIC_URL`: `http` or `https`, a host, an optional port, no path. Unset, nothing changes: links are addressed and answered at `PUBLIC_URL`
- **Addressing.** With it set, `short_url` in a link's JSON is `SHORT_URL/<slug>`
- **Matching the host.** A request is on the short host when the host of its `Host` header (or, for HTTP/2, its URI authority) equals the host of `SHORT_URL`, compared without regard to case, with the port and a trailing dot ignored. IPv6 hosts are compared without brackets. `X-Forwarded-Host` is never read: a reverse proxy must pass the original `Host` on (`proxy_set_header Host $host` in nginx), as it must for any host based setup
- **Ports are ignored, so the hosts must differ.** `SHORT_URL` and `PUBLIC_URL` with the same host and different ports are refused at start, since the matching could not tell them apart. This keeps one rule for the host everywhere, including `check_target`
- **What the short host answers.** Only `GET` or `HEAD` of `/healthz` and of one path segment that could be a slug, optionally followed by `+` to ask for the link's preview page (it shows the destination and counts no click, see docs/API.md). A slug that is a live link redirects as always; everything else (the dashboard, the API, assets, `/readyz`, `/metrics`, an unknown slug, other methods and deeper paths) is `404`, with no cookie set. The reserved slug list is unchanged: every name the application answers is reserved, so none can be mistaken for a slug
- **The dashboard host** is any other host, and works exactly as before, redirects included, so old links and a single host deployment keep working
- **An unknown slug is `404` on both hosts** (added 2026-11-29). A `GET` or `HEAD` of a path that is a valid, non-reserved slug, with or without the preview `+`, and has no live link answers `404` with a small server-rendered page that says nothing about why, on the dashboard host too, so link checkers and crawlers see a real not found instead of the frontend's own page with `200`. This is safe because every route of the frontend starts with a reserved name; a test walks `frontend/src/routes` and fails on a first segment that is not reserved, and on an embedded file at the top named like a slug. Before setup there are no links, and such a path still reaches the frontend
- **Targets** may not point at either host, so short links cannot chain through one another or through the application
- **Not done.** Cookies and CSRF are untouched: the short host never serves anything that reads them. The setup wizard does not ask for `SHORT_URL`; it is set in `.env` or the environment

## Consequences

- No application surface, cookie or HSTS-bearing page lives on the short domain
- Operators point two names at the same process and keep the `Host` header intact through the proxy
- A request with an unknown `Host` is treated as the dashboard host, as today
