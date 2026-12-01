# HyWarp

An open source, self-hosted URL shortener written in Rust. HyWarp is one binary: download an archive, run `./hywarp service start` and finish the setup wizard in the browser. The only runtime dependency is the database.

Website: https://hywarp.com

## Status

Early development, not yet released. Short links with redirects and click statistics, personal workspaces, organizations with roles, invitations, a logo and their own activity log, switched in the sidebar, API tokens, tags, link expiry and disabling, mobile-only links, QR codes, CSV import and export, and abuse controls work; see [PROGRESS.md](PROGRESS.md).

## Download and install

Each release on the [releases page](https://github.com/hyscaler/HyWarp/releases) has an archive per system, with `SHA256SUMS.txt` and an SBOM. Unpack it where the installation should live, as an ordinary user; the folder is the whole installation. Running `service start` with no configuration starts the setup wizard and prints its address and a one-time secret.

Linux (x86_64 or ARM64, static binaries):

```sh
tar -xzf hywarp_0.1.0_linux_amd64.tar.gz     # or linux_arm64
cd hywarp && ./hywarp service start
```

macOS 11 or later (Apple silicon or Intel). The binary is not signed, so remove the quarantine flag a browser download carries:

```sh
tar -xzf hywarp_0.1.0_macos_arm64.tar.gz     # or macos_amd64
xattr -dr com.apple.quarantine hywarp
cd hywarp && ./hywarp service start
```

Windows (x86_64), in PowerShell. The binary is not signed, so SmartScreen may ask once ("More info", then "Run anyway"):

```powershell
Unblock-File hywarp_0.1.0_windows_amd64.zip
Expand-Archive hywarp_0.1.0_windows_amd64.zip -DestinationPath $env:LOCALAPPDATA
cd $env:LOCALAPPDATA\hywarp; .\hywarp.exe service start
```

To start it at boot, each archive has a script: `sudo ./install-systemd.sh` on Linux (or `./install-cron.sh` without root), `sudo ./install-launchd.sh` on macOS, and `install-task.ps1` from an elevated PowerShell on Windows. [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md) covers each system, upgrades and running behind a reverse proxy.

## Planned

- **Short links**: create, edit and delete short links with custom or generated slugs, fast redirects, and click statistics. Detailed analytics per link (visitors, devices, screen sizes, places) are an opt-in of the installation. A link can be mobile only: phones and tablets are redirected, and a desktop sees the QR code of the short link to scan instead ([ADR 0021](docs/adr/0021-mobile-only-links.md))
- **Personal workspaces and organizations**: every user has a personal workspace and can belong to any number of organizations, joined by invitation only, with Owner, Admin, Member and Viewer roles ([ADR 0011](docs/adr/0011-organizations.md))
- **API**: create links from scripts and tools with personal API tokens

## Foundation

- **One binary** with the frontend embedded, which runs in the foreground or as a background service (`service start|stop|restart|status|log`) on Linux, macOS and Windows
- **Setup wizard** in the browser, guarded by a one-time secret the server prints, or in the terminal (`hywarp setup`). It writes `.env` (mode 0600) and creates the first admin
- **Databases**, chosen in the setup wizard, through one set of portable queries:
  - SQLite, a file in the installation folder
  - PostgreSQL
- **Accounts**: Argon2id passwords, cookie sessions with CSRF tokens, rate-limited logins, TOTP two-factor sign-in (optional, or required for admins or everyone), admin and member roles, and `hywarp admin reset-password` for recovery
- **Self sign-up** for visitors, rate-limited, creating member accounts
- **CAPTCHA**, optional, on sign-up, password reset requests and repeated failed sign-ins: Cloudflare Turnstile, hCaptcha or Google reCAPTCHA
- **Single sign-on** with any OpenID Connect provider (Google, Microsoft, Keycloak and others)
- **Email** over SMTP: password reset links, and confirmation of self sign-ups
- **Records** keep `created_at` and `updated_at` (ADR 0009)
- **Audit log** of sign-ins and admin actions, with an admin page
- **Metrics** for Prometheus at `/metrics`, behind a token
- **API tokens** for scripts, shown once and stored hashed, revocable by their owner or an admin
- **Authors**: records keep who created and last changed them
- **Soft deletes**: deleted users can be restored by an admin
- **History**: every create, update and delete keeps a version admins can browse
- **Home page** at `/`, the same on every installation: what HyWarp does, and the two ways in (an account on this server, or hosting it yourself), with the application at `/dashboard`
- **Frontend**: [shadcn-admin](https://github.com/satnaing/shadcn-admin) (stone base color with a bronze accent) with sign-in, user management, profile and security settings
- **Gates** at HyScribe's level: 100% line, region and function coverage, mutation testing, fuzz targets, cargo-deny, cargo-audit, cargo-vet, gitleaks, a strict clippy deny list and `forbid(unsafe_code)`, run locally before each push
- **Releases**: reproducible archives with an SBOM and checksums, for:
  - Linux (x86_64 and arm64, static musl)
  - macOS (x86_64 and arm64)
  - Windows (x86_64)
- **Start at boot**: a hardened systemd unit, a launchd daemon and a Windows scheduled task, with install scripts, in the archives ([ADR 0019](docs/adr/0019-start-at-boot.md))
- **Docker**: an optional image of the same binary (`Dockerfile`)
- **CI**: GitHub Actions run every gate on `test-*` tags, and also publish a GitHub release on `vX.Y.Z` tags (docs/TESTING.md)

## Develop

```sh
eval "$(scripts/test-db.sh up)"            # database servers for the tests, in Docker
cargo test --workspace
(cd frontend && npm ci && npm run build)   # embedded on the next cargo build
cargo run -p hywarp                         # first start: setup mode on :8080
(cd frontend && npm run dev)               # live reload, proxied to :8080
```

Rust 1.99 or newer and Node 24 are needed. AGENTS.md lists every command and the working rules.

## Layout

| Path | What |
| --- | --- |
| `crates/hywarp` | The binary: command line, server start, service commands, terminal wizard, account recovery |
| `crates/hywarp-http` | axum routes: setup API, auth, users, health, security headers, embedded assets |
| `crates/hywarp-setup` | Wizard steps shared by the browser and terminal |
| `crates/hywarp-db` | Portable queries and migrations for every supported engine |
| `crates/hywarp-links` | Short link rules: slugs, target URLs and generated slugs, with no I/O |
| `crates/hywarp-auth` | Passwords, tokens, TOTP |
| `crates/hywarp-config` | `.env` loading and writing |
| `crates/hywarp-service` | Lock, pid, signals, stop requests, logs: the service pattern |
| `crates/hywarp-web` | Embeds `frontend/dist` at build time |
| `frontend/` | The shadcn-admin single-page app |
| `fuzz/` | Fuzz targets (cargo-fuzz, nightly) |
| `scripts/` | Packaging, smoke test, SPDX check, test database |
| `docs/` | Architecture, API, deployment, security model, testing, ADRs |

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/API.md](docs/API.md)
- [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md), [docs/SETUP_WIZARD.md](docs/SETUP_WIZARD.md)
- [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md), [SECURITY.md](SECURITY.md)
- [docs/TESTING.md](docs/TESTING.md), [coverage-exclusions.md](coverage-exclusions.md)
- [docs/adr/](docs/adr/): the decisions behind all of the above

## License

HyWarp is free software under the [GNU Affero General Public License v3.0 or later](LICENSE). If you run a modified HyWarp as a network service, you must offer its source to the users of that service. Third-party notices are in [THIRD_PARTY.md](THIRD_PARTY.md).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). Report security issues privately, as [SECURITY.md](SECURITY.md) describes.
