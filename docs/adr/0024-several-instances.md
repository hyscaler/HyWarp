# 0024: Several servers on one PostgreSQL database

- Status: Accepted
- Date: 2026-12-01
- Amends: [ADR 0002](0002-single-binary-service.md), [ADR 0010](0010-single-sign-on.md), [ADR 0016](0016-abuse-controls.md)

## Context

One server serves an installation (ADR 0002), and some state lived in its memory on that assumption: the single sign-ons under way, the rate limits, and the blocked hosts. Operators who want redundancy, or more than one machine behind a load balancer, need several servers on one database. With two servers:

- A single sign-on started on one fails when the provider sends the browser back to the other
- An admin's change to the blocked hosts reaches only the server that made it; the others keep redirecting to a blocked host until they restart
- Failed logins spread over the servers each meet a limit of their own, so N servers allow N times the guesses
- Two servers starting a new version together could both migrate, and two setup wizards on one empty database could both create an admin

## Decision

### PostgreSQL only

Several servers are supported on PostgreSQL. SQLite stays one server: a server on SQLite holds an exclusive lock on `<file>.lock` beside the database while it runs, so a second one on the same file, from another folder, stops with a message that names PostgreSQL. Each server keeps its own folder (`.env`, `data/`, `logs/`, `run/`; ADR 0002 holds for each). Integer IDs stay: one sequence per table serves every server.

### What moved into the database (migration 0015)

- **Single sign-ons under way** (`sso_pending`): the PKCE verifier, nonce, landing path and token endpoint, under the SHA-256 of the state, for ten minutes. The callback reads the row and then deletes it, and uses it only when its own delete removed it; of two callbacks with one state, on one server or two, exactly one gets it (PostgreSQL makes the second delete wait for the first and then find nothing). The verifier and nonce are stored as they are, since the token request needs the verifier; without the code the provider sends to the browser they give nothing, and they end in ten minutes
- **Shared rate limits** (`rate_limit_events`): one row per counted attempt, under the SHA-256 of its key, so no address or email is stored. A key's count is the rows after `now - window`, its wait the time until the oldest leaves the window: the same sliding window as the memory limiter, so every limit and `Retry-After` reads as before. A fixed-window counter row would have been one row per key, but allows twice the limit across a window boundary. A check that cannot read the database refuses the request (`500`, failing closed); a count or clear that cannot be written is logged, since the answer is decided by then and a database that fails there fails the next check too
- **The blocklist's version** (`blocklist_version`): one row, increased in the same write as every change to the blocked hosts. PostgreSQL holds the row's lock until the write commits, so the version other servers read only goes up with committed changes

### Rate limits: which are shared

| Limit | Where | Why |
| --- | --- | --- |
| Failed logins (20 per address, 5 per account) | Database | Password guessing: a per-server count multiplies the guesses by the number of servers |
| CAPTCHA after 3 failed logins | Database | The same count as the failed logins, read once per login |
| Wrong TOTP codes (5 per pending login) | Database | Code guessing, as above |
| Sign-ups (5 per address) | Database | Bulk accounts |
| Password reset requests (per address and per email) | Database | Mail sent to an address of the caller's choosing |
| Invitations (20 per inviter) and resends (3 per invitation) | Database | Mail sent to addresses of the inviter's choosing |
| Wrong setup secrets (5 per address) | Memory | Setup mode has no database yet, and each server prints a secret of its own, so a per-server count limits the guesses at that server's secret exactly |
| Link creation (`LINK_CREATE_PER_HOUR` per user, and per organization token, ADR 0026) | Memory | A signed-in user's spam budget: N servers allow N times the links, which is a nuisance limit, not a security one, and link creation should not wait on another write |
| Screen size reports (60 per address per minute) | Memory | On the visitor's path after a redirect; a report changes one row's screen size and nothing else |

Redirects query nothing new.

### Blocked hosts: a version check

Each server keeps its copy of the blocked hosts in memory with the version it loaded and when it last confirmed it. A redirect uses the copy while it was confirmed less than 5 seconds ago (`BLOCKLIST_CHECK_SECONDS`). After that, the next use reads the version (one small query, at most once per 5 seconds per server) and reloads the list only when the version moved. A change on a server drops its own copy at once, as before. **A change made on one server reaches every other within 5 seconds.** The version is read before the list, so a change that lands between the two reads makes the next check load again; an old list is never kept under a new version. In the common case the redirect is still one query.

Takedowns need nothing: the redirect reads them in the query it already runs (ADR 0016), so every server sees a takedown at once.

### Migrations and the first install

- sqlx's migrator already takes a PostgreSQL advisory lock (keyed by the database's name) around a migration run and releases it when done. Two servers starting together on a new version: the second waits, then finds every migration applied. A test starts four on one empty database at once. A failed run closes its connection, which ends the lock
- The first admin is created under an advisory lock of HyWarp's own, on a connection outside the pool that is closed afterwards, so the lock never outlives the install. Install migrates, then takes the lock and creates the admin only when the database has no admin yet. Of two setup wizards installing on one empty database at once, the second waits, finds the first one's admin, creates no account, writes its own `.env` and switches to ready mode: it joined (`"joined": true` in the answer of `POST /api/v1/setup/install`, audit event `setup.joined`, a closing screen in the browser wizard with a link to sign in, a line in the terminal wizard). Joining grants nothing: the wizard needs the server's one-time secret and the database's URL with its password, and it makes no account. An email that a member of the database has while no admin exists is still refused (`EmailTaken`)

### What runs on every server

- **The hourly sweep** deletes expired sessions, ended sign-ons, attempts no window counts, and click rows past their retention. Each delete removes only what has ended, so two servers running it at once remove nothing twice; it needs no lock
- **The click queue** of each server writes its own clicks. The counters are updated with an update-or-insert that already handles a concurrent insert (ADR 0013), so clicks from several servers add up
- **Metrics** stay per server: each counts its own requests, and Prometheus scrapes every server. Totals are summed in Prometheus
- **The GeoIP database** is read by each server from its own folder. A background download of a free database, when one is configured, runs on every server, each fetching its own copy; that is a few downloads a month per server and keeps the servers independent
- Sessions, API tokens, CSRF tokens, invitations, email links and the screen report tokens were in the database already

## Consequences

- Behind a load balancer, any request may reach any server, with no sticky sessions
- The worst case for a blocked host is 5 seconds of redirects on the other servers after the change, and 5 seconds of `410` after it is lifted
- Every failed login, wrong code and limited request writes a row, as the audit log already does for failed logins; the sweep removes them after 15 minutes
- Link creation and screen reports are limited per server, so N servers allow N times those budgets
- SQLite installations behave as before, with three more small tables and one more version query every 5 seconds
- An older binary refuses to start on a database a newer one has migrated (sqlx finds migrations it does not know), so an upgrade replaces the binary of every server; servers already running keep working, since migrations only add (ADR 0004)
