# 0028: A retention for the audit log

- Status: Accepted
- Date: 2026-12-01
- Amends: [ADR 0009](0009-record-keeping.md)

## Context

Audit events record who did what and from which address: sign-ins and failed sign-ins, account and link changes, organization actions. Until now they were never changed or deleted (ADR 0009, docs/SECURITY_MODEL.md), so every client address stayed for as long as the installation ran. The GDPR's storage limitation (Art. 5(1)(e)) allows personal data to be kept only as long as its purpose needs, and an operator has to be able to name that time in a privacy policy. A security record has a purpose that outlasts the address in it: what happened to an account a year ago still matters when the address it came from no longer does.

## Decision

- **`AUDIT_RETENTION_DAYS`** (30 to 3650, default 365): the hourly sweep deletes, for good, every event recorded longer ago than this. A year covers the usual look back after an incident or a dispute; 30 days is the floor, below which the log stops being a security record
- **`AUDIT_IP_RETENTION_DAYS`** (1 to `AUDIT_RETENTION_DAYS`, default 90, or the retention itself when that is shorter): the same sweep clears the `ip` of every event older than this and keeps the event. Who did what, and when, outlives the address it was done from. 90 days is long enough to look into a burst of failed sign-ins or an abuse report, the two uses of the address
- Both run in the sweep that already removes expired sessions and old click rows (ADR 0022), on every server, now and every hour. A failure is logged at debug level and tried again the next hour, as the other parts of the sweep are
- **Organization activity** (`GET /api/v1/organizations/{id}/activity`) reads the same table, so it loses events past `AUDIT_RETENTION_DAYS` too. It never showed addresses, so the second setting changes nothing there
- **Other personal data in events.** `created_by_email` and the few words of `detail` (a member's email, for example) stay until the event is deleted: they say who acted, which is the point of the record, and they go with it
- `hywarp config check` prints both in its `Privacy:` block

## Consequences

- ADR 0009 said audit events are append-only. They still are while they live: no route changes or deletes one, and the sweep is the only writer besides the insert. What it removes is fixed by two settings an operator can state in a policy
- An event older than a year is gone, also for site admins and for an investigation that starts late. An operator who needs longer sets up to ten years, and keeps a reason for it
- The `visitor.erased` events of detailed analytics age out like the rest
