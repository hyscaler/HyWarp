# Deployment

## The archive

Each release has an archive per platform (`hywarp_<version>_<os>_<arch>.tar.gz`), `SHA256SUMS.txt` and a CycloneDX SBOM. An archive holds one folder:

```
hywarp/
  hywarp            the binary, frontend included
  .env.example     every setting, documented
  README.txt       quick start
  LICENSE, THIRD_PARTY.md
```

That folder is the installation. Everything the server writes stays in it, private to the user running it:

| Path | What |
| --- | --- |
| `.env` | Configuration and secrets, mode 0600; the server refuses a readable one |
| `data/hywarp.db` | The SQLite database, if chosen |
| `logs/hywarp.log` | Service output, rotated at 10 MiB, five kept |
| `run/` | `hywarp.lock` (held while running), `hywarp.pid`, `hywarp.stop` |

`HYWARP_HOME` moves the installation folder away from the binary's.

## Install

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing
tar -xzf hywarp_1.0.0_linux_amd64.tar.gz
cd hywarp
./hywarp service start      # prints the setup secret
```

Run it as an ordinary user, never root (it refuses). The Linux binaries are static; no libraries are needed.

## Behind a reverse proxy

Keep `BIND_HOST=127.0.0.1`, put nginx or Caddy in front with TLS, and set `BEHIND_PROXY=true` and `PUBLIC_URL=https://...`. With an `https` public URL the session cookie is `Secure` and HSTS is sent. The proxy must set `X-Forwarded-For`; without `BEHIND_PROXY` the header is ignored, so clients cannot forge their address.

## A separate short-link domain

Set `SHORT_URL=https://short.example` to address links there, apart from `PUBLIC_URL` ([ADR 0014](adr/0014-short-link-domain.md)). Point both names at the same process and make the proxy pass the original `Host` header on (nginx: `proxy_set_header Host $host;`). The short host answers redirects and `/healthz` only; the hosts must differ, since ports are not compared.

## Start at boot

The service commands manage the process, not the boot. Each archive carries what starts the server at boot on its system; stop the background copy first (`./hywarp service stop`), since the system then runs the server itself:

- **Linux** (systemd): `sudo ./install-systemd.sh` writes `/etc/systemd/system/hywarp.service` for this folder and the user that owns it, then enables and starts it. The unit runs `hywarp start` in the foreground as that user, restarts it on failure, keeps its log in the journal (`journalctl -u hywarp`), and confines it: no new privileges, a read-only system except the installation folder, no capabilities. `--print` shows the unit without installing it
- **cron** anywhere: `@reboot /opt/hywarp/hywarp service start`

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

## Docker (optional)

```sh
docker build -t hywarp .
docker run -d -p 8080:8080 -v hywarp:/var/lib/hywarp hywarp
docker logs <container>    # the setup secret
```

The image runs as user 10001, keeps its installation in the `/var/lib/hywarp` volume and has a health check on `/healthz`.

## Build the archives

On Linux, with cargo-zigbuild and zig:

```sh
(cd frontend && npm ci && npm run build)
scripts/package.sh x86_64-unknown-linux-musl dist
scripts/smoke-test.sh dist/hywarp_*_linux_amd64.tar.gz
```

Builds are reproducible: the same commit and toolchain give the same bytes.

CI builds every archive on `test-*` and `vX.Y.Z` tags, and publishes them as a release on `vX.Y.Z` tags.
