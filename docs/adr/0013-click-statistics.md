# 0013: Click statistics

- Status: Accepted
- Date: 2026-11-28

## Context

People who share a short link want to know how often it is followed, and from where. A short link service sees every visitor, so what it keeps about them is a privacy decision before it is a feature, and the redirect is the one request that must stay fast whatever happens to the statistics.

## Decision

- **What is kept.** One counter per link, UTC day, referrer host and bot flag. No IP address, no full user agent, no full referrer URL, no cookie, no visitor identifier. A visitor cannot be told apart from another, or followed from one day to the next
- **Referrer host.** Only the host of the `Referer` header: `http` or `https`, no credentials, a plain DNS name (letters, digits and inner hyphens in labels of 1 to 63 characters, at most 253 in all), lower-cased, with no port, path or query. IP addresses, other schemes and anything else count as no referrer, and so do clicks from this service's own host (the dashboard). The parser (`hywarp_links::referrer_host`) has a fuzz target
- **Bot flag.** A guess from the `User-Agent` (`hywarp_links::is_bot`): none at all, or a name such as `bot`, `crawler`, `preview`, `curl`. The agent itself is thrown away. The statistics show bots apart so that link previews and monitors do not read as readers; the flag never decides anything about a request
- **Bounded growth.** A link keeps at most 25 distinct referrer hosts per day; others that day count under no host. A sender of forged `Referer` headers cannot grow the table without bound. The table holds at most `links x days x 26 x 2` rows
- **Not counted.** `HEAD` requests (they ask what a `GET` would answer, and link checkers send them) and any request that does not redirect: unknown or deleted slugs, links in a deleted workspace
- **The redirect never waits for it.** The click is counted in a task started after the redirect is decided; a failure is logged at `warn` (`click not recorded`, without the visitor's data), counted in `hywarp_clicks_lost_total`, and never changes the answer. Clicks still in flight when the server stops are lost, which is accepted for statistics. `hywarp_redirects_total` counts every redirect, `HEAD` included
- **Portable counting.** An increment is an `UPDATE` of the row, then an `INSERT` when it matched nothing; if that insert hits the unique key because another click inserted the row first, the `UPDATE` is repeated once. No `ON CONFLICT`, so it is the same on every engine (ADR 0004)
- **Reading.** `GET /api/v1/links/{id}/stats` answers the total, a per-day series (zero days included) for the last 1 to 366 days, 30 by default, and the top 10 referrer hosts over that range, to every member of the link's workspace, viewers too; a non-member gets `404`, and so does a site admin who is not a member (ADR 0011). Link responses carry `clicks`, the all-time total, from one correlated subquery in the same statement as the list
- **Deleted links.** Statistics stay when a link or its workspace's links are deleted, and a restored link continues from its total. The table has no foreign key to links, like `links_history`

## Why counters are not soft deleted and have no history

ADR 0009 requires soft deletes, authors and history of tables of records. A click counter is not a record that someone creates, edits and deletes: it is an aggregate of events, written only by incrementing, never edited by a person and never deleted by one. Authors would be the anonymous visitors, whom this decision declines to identify; a history of a counter would store every value it ever had, which is the click log we decline to keep; a soft delete has nothing to hide or restore. So `link_clicks` keeps `created_at` and `updated_at` and nothing else of ADR 0009. The link it belongs to keeps all of it, and deleting a link changes no counter.

## Consequences

- The dashboard shows a click column and a per-link chart without any visitor data
- All-time totals in the list cost a sum over a link's rows (a few per day), read in the same query. If a link lives for years with many hosts, a roll-up table is the next step
- Rows are never pruned yet. A retention setting would be a new decision
- No unique visitors, countries or devices: they would need what this decision keeps out
