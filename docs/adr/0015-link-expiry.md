# 0015: Link expiry and disabling

- Status: Accepted
- Date: 2026-11-28

## Context

Campaign links, one-time shares and links that went wrong need to stop redirecting without being deleted: the owner wants the statistics, the history and the slug to stay. Deleting is not that, since it frees the slug for anyone to take.

## Decision

- **Two nullable columns** on `links` and `links_history` (migration 0009): `expires_at` (Unix seconds) and `disabled_at` (Unix seconds, set when disabled). Every version of a link keeps both, so history shows when a link was switched off or its expiry moved
- **Status is derived, never stored.** `active`, `expired` (`expires_at` is at or before now) or `disabled` (`disabled_at` is set; it wins over expired). The pure function `link_status` in `crates/hywarp-links` decides it for the redirect and for the JSON, so both always agree
- **`410 Gone`, not `404`.** The link existed and is deliberately unavailable, and `410` tells browsers, crawlers and link checkers to stop asking. A `404` would be indistinguishable from a typo and from a deleted link. The body is a small fixed HTML page that says the link is no longer available and never names the target or the owner, so a link that was disabled because its target turned out to be harmful does not keep advertising it. The page is `no-store`, so enabling a link or moving its expiry takes effect at once
- **Same on both hosts, for `GET` and `HEAD`.** The main host and the short host ([ADR 0014](0014-short-link-domain.md)) answer alike. The page lives in one function, `gone`, so other reasons for `410` can share it
- **No click is counted** for an expired or disabled link, and `hywarp_redirects_total` does not move: nobody was redirected
- **The redirect stays one query.** The lookup that finds the target also returns `expires_at` and `disabled_at`; the decision is made in memory against the clock
- **Expired links stay owned.** The slug is not freed, the link stays in its workspace and in its list, and it can be revived by moving the expiry to the future or clearing it. Freeing the slug on expiry would let someone else take an address people still have printed or bookmarked, which `410` exists to prevent. Deleting remains the way to free a slug
- **API.** Create and update accept `expires_at` (an integer, or `null` to clear it when updating) and `disabled` (a boolean). `expires_at` must be in the future when a link is created, and when an update changes it; sending the expiry a link already has is allowed, so an expired link can be edited without touching its expiry. Authorization is that of editing a link: its creator, or an Admin or Owner. Every change is a `link.updated` audit event and a history version (`link.created` for a link made with them)
- **No new parser.** `expires_at` is an integer read by serde, so there is no fuzz target; the dashboard's date and time picker works in the browser's time zone and sends Unix seconds

## Consequences

- A `410` lets operators and monitoring tell "gone on purpose" from "never existed", and it is sent with `Cache-Control: no-store`, so reviving the link takes effect at once
- Expired links count against the unique slug space until deleted
- There is no scheduled job: expiry is evaluated at each request, so it is exact to the second with no lag
- Disabling a link that is disabled already keeps the first `disabled_at`
