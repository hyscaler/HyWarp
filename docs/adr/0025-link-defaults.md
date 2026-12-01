# 0025: Link defaults per organization

- Status: Accepted
- Date: 2026-12-01

## Context

[ADR 0023](0023-organization-switcher-and-settings.md) left room for two more sections of the organization settings. The first is link defaults: an organization that wants its links to expire after a month, to open only on phones, or to keep custom slugs to the people who manage it, has to ask every member to remember it. The owner asked for a default expiry, a default for mobile-only links, and a switch for whether Members may choose slugs.

## Decision

- **Three settings per organization**, kept on its `workspaces` row and in every version of it (migration 0016, both engines; [ADR 0009](0009-record-keeping.md)):
  - `default_expiry_days`: none, or 1 to 3650 days after creation
  - `default_mobile_only`: off or on ([ADR 0021](0021-mobile-only-links.md))
  - `members_custom_slugs`: on or off; Admins and Owners always choose slugs
- **A new organization starts with links as they were before**: no expiry, every device, Members choose slugs. Personal workspaces have no defaults; their columns keep these values and nothing changes them
- **Who.** Owners and Admins set them with `PUT /api/v1/organizations/{id}/link-defaults`, a full replacement, in a "Link defaults" tab of the settings. Every member reads them in the `Workspace` JSON, so the link wizard knows them. Each change is an `organization.link_defaults_changed` event with the new values in a few words, and a version of the organization
- **The server applies them, on create only.** A field left out of `POST .../links` takes the default; a field that is sent is kept, `"expires_at": null` included, which says "never". Editing a link never applies defaults: it keeps what it has
- **The slug rule is the server's.** When `members_custom_slugs` is off, a Member (a person or an organization token in that role) who sends a non-empty slug gets `403`, and so does a Member who changes a link's slug; sending the slug the link already has is no change and passes. `403` rather than `422`: the value is valid and the request would succeed from an Admin, so the refusal is about the role, as a Viewer's create is. The wizard disables the slug field for such a Member and says why, as a convenience
- **CSV import** follows the same rules row by row, since a cell cannot tell "left out" from "empty": an empty `expires_at` or `mobile_only` cell, or a file without the column, takes the default; a value is kept. A Member's row with a slug is refused as a problem of that row on `slug`, inside the import's usual `422`, because an import reports every refusal by row and column so the file can be fixed, and creates all or nothing. An export reads back unchanged except that links which never expire get the default expiry when imported into an organization that has one
- **The wizard** starts a new link's expiry and mobile-only switch from the defaults and says where they came from; the user may change both. Clearing a defaulted expiry sends `null`

## Consequences

- Migration 0016 adds the three columns to `workspaces` and `workspaces_history`
- Defaults are not retroactive: existing links keep their expiry and flag
- A default expiry counts from each link's creation, so it never makes a new link already expired
- Admins and Owners can still create links without an expiry or for every device by sending the field; the defaults are a starting point, not a policy. A rule that forces a value would be a new decision
