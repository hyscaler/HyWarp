# 0020: Optional CAPTCHA on the public forms

- Status: Accepted
- Date: 2026-11-30

## Context

Rate limits count per address (ADR 0016, docs/SECURITY_MODEL.md). A bot spread over many addresses stays under each limit and can still sign up in bulk and create spam links, the main abuse of a public shortener. A CAPTCHA asks each sign-up for proof that costs a bot more than a request does.

A CAPTCHA is a call to somebody else's service, and ADR 0002 says an installation needs nothing at run time but its database. So this is opt-in: off by default, and an installation that does not set it up makes no such call and serves no third-party script.

## Decision

### Configuration

- Three settings in `.env`, all three or none: `CAPTCHA_PROVIDER` (`turnstile`, `hcaptcha` or `recaptcha`), `CAPTCHA_SITE_KEY` and `CAPTCHA_SECRET_KEY`. One or two of them, an unknown provider, a site key with anything but letters, digits, `-`, `_` and `.`, or a secret key with a space in it stops the server at start with a message naming the setting
- `CAPTCHA_SEND_CLIENT_IP` (default `false`) also sends the visitor's address to the provider with each check. It is off unless asked for: the provider needs the token only
- The secret key is a `Secret`: redacted in debug output, shown as `***` by `hywarp config check`, never sent to the browser and never logged. The setup wizard does not ask about any of this

### Providers

One enum, `CaptchaProvider` in `hywarp-config`, holds what differs: the name, the address tokens are checked at, and the sources the Content Security Policy must allow. All three check a token the same way: a form `POST` of `secret`, `response` and optionally `remoteip`, answered by JSON with a boolean `success` and a list of `error-codes`.

| Provider | Checked at | Script the page loads |
| --- | --- | --- |
| Cloudflare Turnstile | `https://challenges.cloudflare.com/turnstile/v0/siteverify` | `https://challenges.cloudflare.com/turnstile/v0/api.js` |
| hCaptcha | `https://api.hcaptcha.com/siteverify` | `https://js.hcaptcha.com/1/api.js` |
| Google reCAPTCHA | `https://www.google.com/recaptcha/api/siteverify` | `https://www.google.com/recaptcha/api.js` |

- The page renders each widget explicitly and reads the token from its callback, so the providers' own form field names (`cf-turnstile-response`, `h-captcha-response`, `g-recaptcha-response`) are not used. The API has one field for all three: `captcha_token`
- **reCAPTCHA is v2, the checkbox.** It answers pass or fail like the other two, so one code path serves all three, and a person who is doubted gets a challenge to solve, with an audio one for people who cannot see the images. v3 answers a score and never shows a challenge: it would need a threshold setting, tuning per site, and a second step for people who score low. A v3 key does not work with this mode

### Where a token is needed

- **Sign-up: always**, also with an invitation. An invitation does not stand in for the challenge: a member could otherwise invite addresses of their own and sign each one up unchallenged
- **Asking for a password reset: always**
- **Sign-in: only after failures.** A sign-in needs a token once its address or its account has 3 failed sign-ins in the limiter's 15-minute window (`LOGIN_CAPTCHA_AFTER`), counted by the counters that already hold the limits of 20 per address and 5 per account. A first sign-in is never slowed. A successful sign-in clears the account's count, not the address's. A challenge that does not pass counts against the address like a failed sign-in, so the 20th in the window answers `429` and the provider is not asked again
- **Never**: API tokens, the redirect of a short link, the second step of a sign-in (TOTP), single sign-on, and links sent by email (reset, confirmation). A signed-in member who looks up or accepts an invitation is not challenged either: the session and the emailed token are the proof

### The server is the gate

- The token is checked before any lookup by email, any password hash and any email. On sign-up the other fields are checked first, in memory, so a token is not spent on a form that could not pass
- A missing, refused, used or expired token answers `422` with `errors.captcha_token`, shaped like every other field error. A used token is refused by the provider, which accepts each token once
- The answers stay blind to whether an email has an account: a reset request is refused or accepted the same way for both, and a refused one does not count against the email's three requests, only against the address
- **Fail closed.** When the provider cannot be reached, answers anything but `2xx`, takes more than 5 seconds, sends more than 16 KiB, sends something that is not a verdict, or blames our request (a wrong secret key), the form answers `503` with "The challenge could not be checked. Try again in a moment." and one warning is logged. Failing open would let a bot through whenever it could make the check fail. The cost: while a provider is down, nobody signs up or asks for a reset, and addresses with failed sign-ins cannot sign in. Sign-ins without failures, API tokens and redirects go on
- The log line names the provider and the reason: a status, a timeout, or which of our own known error codes came back. It never holds the token, the secret key or anything the provider sent that is not on that list

### The outbound call

- Through the HTTP client the project already has for single sign-on (`hyper-rustls` with the `ring` provider, ADR 0010), now in `hywarp-http/src/outbound.rs` for both. No new dependency
- The addresses are constants and all HTTPS. No redirect is followed, so an answer comes from the address that was asked. 5 seconds for the whole exchange, 16 KiB at most
- The answer is read strictly: one JSON object with a boolean `success` and, when present, a list of strings in `error-codes`. `parse_verdict` has the `captcha` fuzz target
- The host name in the answer is not compared with `PUBLIC_URL`. Each provider already ties a site key to the domains entered in its dashboard, and the providers' public test keys answer with a host name of their own
- Tests run a provider of their own on a local port and point the check at it through `Runtime::captcha_verify_url`, which no setting reaches. No test calls a real provider

### Content Security Policy

Without a CAPTCHA the policy is what it was, byte for byte. With one, exactly that provider's sources are added, as the provider documents them, and `frame-src` is named (frames otherwise fall under `default-src 'self'`). No inline script is allowed in either case.

| Provider | `script-src` | `frame-src` | `style-src` | `connect-src` |
| --- | --- | --- | --- | --- |
| Turnstile | `https://challenges.cloudflare.com` | `https://challenges.cloudflare.com` | | |
| hCaptcha | `https://hcaptcha.com https://*.hcaptcha.com` | the same | the same | the same |
| reCAPTCHA | `https://www.google.com/recaptcha/ https://www.gstatic.com/recaptcha/` | `https://www.google.com/recaptcha/ https://recaptcha.google.com/recaptcha/` | | `https://www.google.com/recaptcha/` |

The dashboard is one page, so the policy goes out with every answer, not only with the three forms. `frame-ancestors 'none'` and `X-Frame-Options: DENY` stay: nobody frames HyWarp.

### Frontend

- `GET /api/v1/auth/captcha` tells the page whether a CAPTCHA is on, which provider and the site key, as `GET /api/v1/auth/sso` does for single sign-on
- The provider's script is loaded by the sign-up and forgot-password forms, and by the sign-in form only after the server asked for a token. No other page loads it, and no page does when the CAPTCHA is off
- The widget follows the light or dark theme and is drawn compact where 300 px do not fit. Submitting without a token says "Complete the challenge to continue." on the page instead of disabling the button. A blocked script and a failed challenge each get a plain message. After every refused submit the widget starts a fresh challenge, since a token passes once

## Consequences

- An installation that turns this on depends on its provider for sign-ups and password resets, and tells it each visitor's browser address by loading its script (and, with `CAPTCHA_SEND_CLIENT_IP`, the address the server saw). docs/SECURITY_MODEL.md says what is sent
- A CAPTCHA raises the cost of bulk sign-ups; it does not stop solving services. The per-address limits, link creation limits and abuse controls (ADR 0016) stay
- The widget's own accessibility is the provider's. Turnstile usually asks nothing of the visitor; hCaptcha and reCAPTCHA can ask for a visual or audio challenge
- One provider per installation. Changing provider is a change of three settings and a restart
- The sources each provider needs are theirs to change. If a widget stops loading after a provider moves its files, the table above and `CaptchaProvider::sources` are where to look
