# 0016: Abuse controls: blocked hosts and takedowns

- Status: Accepted
- Date: 2026-11-28
- Amended by: [ADR 0024](0024-several-instances.md), 2026-12-01. Each server of an installation keeps its own copy of the blocked hosts and compares its version with the database's at most every 5 seconds, so a change made on one server reaches the others within 5 seconds

## Context

A public URL shortener with self sign-up is used to hide phishing and malware behind a trusted domain. Site admins need to stop a destination everywhere, and to disable one reported link, without breaking the rule that a site admin sees no organization's links without membership (ADR 0011).

## Decision

### Blocked hosts

- **A pattern is a host name**: lower-case ASCII (an international name in its `xn--` form), labels of letters, digits and `-`, at most 253 bytes, no trailing dot, no scheme, port, path or wildcard. Input is trimmed and lower-cased; anything else is refused. `check_host_pattern` in `hywarp-links` parses it, with the `blocklist` fuzz target
- **A pattern blocks its host and every subdomain**: `evil.example` blocks `evil.example` and `a.b.evil.example`, never `notevil.example`. A single label such as `zip` blocks a whole top-level domain
- **IP addresses are not patterns** (a numeric last label is refused), so targets with an IP address host are not covered. Blocking addresses or ranges is a separate decision
- **Enforced on create and update** of a link: a target whose host is blocked answers `422` with the detail "This destination is blocked. Choose another." and `errors.target_url`. The answer never says which pattern matched
- **Enforced at redirect time**: a link whose target host is blocked answers `410 Gone`, on the main and the short host, with no `Location`, no target in the body and no click counted. Removing the pattern makes it redirect again; nothing about the link changes. Its workspace sees `status: "blocked"` on the link meanwhile (below `taken_down`, above `disabled` and `expired`)
- **In memory**: the redirect never queries the blocklist. It is loaded into a `HashSet` on first use and dropped after every change by an admin, so the next use loads it again. Loads run under the write lock, so a load in flight cannot put an old list back after a change, and a load re-checks the cache once it has the lock, so requests that miss it together load it once. A change and the drop of the cache run together in a task of their own, so an admin's request that is cancelled after the change is committed still drops it. Matching is one set lookup per label of the host. With several servers, each checks its copy against the database's version every 5 seconds (ADR 0024)

### Takedowns

- **By slug**: a site admin takes down the live link with a slug, in whatever live workspace (a link of a deleted organization is not found), with a reason (1 to 500 characters). The takedown record keeps the link's ID, slug and target as they were, and shows the workspace's name. Nothing lists a workspace's links to a site admin, and the link routes still answer `404` to a non-member admin
- **A taken-down link answers `410 Gone`** on the main and the short host, with no target and no click counted
- **Its workspace sees it**: every member sees `status: "taken_down"` (which wins over `disabled` and `expired`, ADR 0015) and `takedown.taken_down_at` on the link; its creator and the workspace's Admins and Owners also see the reason. The link cannot be changed, deleted or restored while a takedown is in force (`409`), so its owners cannot edit it back on or free its slug; only a site admin lifts the takedown. The `UPDATE` statements themselves refuse a link with a takedown in force, so a takedown that lands between the handler's checks and the write still holds
- **Lifting** is the takedown's soft delete; a lifted takedown can be put back in force, unless the link was taken down again since (`409`). At most one takedown per link is in force (a unique index on `link_id, deleted_id`)
- **The redirect checks takedowns in the query it already runs**, a subquery on an indexed column, so no extra round trip

### Record keeping

Both are records under ADR 0009: `created_at/updated_at`, `created_by/updated_by`, soft delete with `deleted_at/deleted_by/deleted_id` and a restore, and `blocked_hosts_history` and `link_takedowns_history` with every version. Every change writes an audit event: `blocked_host.created`, `blocked_host.deleted`, `blocked_host.restored`, `takedown.created`, `takedown.lifted`, `takedown.restored`.

### The 410 page

The same page as expired and disabled links (ADR 0015), from one function (`gone` in `hywarp-http/src/links.rs`), `Cache-Control: no-store`, saying the link is unavailable without saying why or where it went.

## Consequences

- A blocked host takes effect at once for every existing link, without touching the links
- A site admin can act on a reported short link knowing only its slug, and learns nothing about the workspace beyond its name
- Abuse through IP address targets, redirect chains through other shorteners and look-alike hosts is not caught; those need their own controls
- An installation running several servers against one database sees a change on every server within 5 seconds (ADR 0024)
