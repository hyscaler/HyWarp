# 0023: The workspace switcher and organization settings

- Status: Accepted; amended by [ADR 0025](0025-link-defaults.md) and [ADR 0026](0026-organization-tokens.md), which add the Link defaults and API tokens tabs
- Date: 2026-11-30

## Context

[ADR 0011](0011-organizations.md) said a user "switches between them and their personal workspace in the dashboard", and the first build put that switch on the Links page alone, with a separate list of organizations and one long settings page. The owner asked for organizations to work like workspaces that are switched in one place, for invitations that can be sent again, for members in pages, and for settings that cover the whole organization: its profile, members, invitations, activity and the dangerous actions.

Two more sections were planned then and came later: link defaults per organization ([ADR 0025](0025-link-defaults.md)) and API tokens that belong to an organization ([ADR 0026](0026-organization-tokens.md)).

## Decision

### The switcher

- **One workspace for the whole dashboard.** A switcher at the top of the sidebar lists Personal and every organization the user belongs to, each with the user's role. The Dashboard, Links, Tags and the Organization page all show the chosen workspace. "Create organization" is in the switcher
- **Where the choice is kept.** In the browser's `localStorage`, as a map from user ID to workspace ID under `hywarp.workspace`, so it survives reloads and sign-ins and two people sharing a browser each keep their own. It is not kept on the server: it is a view preference, another device may sensibly show another workspace, and the server never trusts it. A new user, a cleared browser or a workspace the user no longer belongs to all fall back to Personal, the first entry of `GET /api/v1/workspaces`
- **How pages read it.** One hook, `useWorkspace()`, answers the list, the current workspace and `select(id)`; no page keeps a workspace of its own. The address carries no workspace in normal use, so copying a page's address does not move the reader's switcher
- **Deep links still open the right workspace.** `/links?workspace={id}`, `/links/new?workspace={id}` and `/organizations/{id}` choose that workspace when the user is a member and then drop it from the address; opening `/links/{id}/edit` switches to the link's workspace. For a workspace the user is not a member of, the page shows the same "not found" whether or not the workspace exists, decided from the user's own list, and the API answers `404` to both as before. The switcher holds IDs only and grants nothing: every route still checks live membership and role on the server
- **Switching clears the address's search.** Page numbers, searches and tabs belong to the workspace left behind
- **The Organization page.** The sidebar's "Organizations" list becomes "Organization": the settings of the chosen organization. With Personal chosen it says Personal is private to the user, offers to create an organization, and lists the deleted organizations the user owns, with Restore

### Settings, in tabs

General, Members, Invitations, Link defaults, API tokens, Activity and Danger zone, as links in one row that scrolls sideways when it does not fit. The tab is in the address (`/organization?tab=members`). Members and viewers do not see Invitations, Link defaults, API tokens and Activity.

- **General.** Name and address stay with Owners (ADR 0011). The new description and logo are "organization settings" in ADR 0011's table, so Admins change them too. A description is one line of at most 280 characters
- **Members** come in pages (`page`, `per_page`, as the other lists) and can be searched by name or email without regard to case. Every member reads the list, as before
- **Danger zone.** Leave, delete (soft, restored from the Organization page of Personal) and a new transfer of ownership: the chosen member becomes Owner and the caller Admin in one write that holds the organization's row (ADR 0012), so it can never leave the organization without an Owner. Several Owners remain possible through the role picker; the transfer is the one step for handing over

### Invitations sent again

- **Resend gives the invitation a new token and a new week.** Only the SHA-256 of a token is stored (ADR 0012), so the link sent before cannot be sent a second time; a resend therefore makes a new one, and the old link stops working. That is also the safer choice: a resend is asked for when the first email went astray, and a link that went astray should not stay usable
- **An expired invitation can be sent again**, which revives it. A resend is refused with `409` when the email has joined since, or has a newer invitation that is still pending
- **Limits.** One invitation is sent again at most 3 times in 15 minutes, so it cannot be used to fill one inbox, and each resend also counts against the sender's 20 invitations per 15 minutes. Both are counted in memory like the other limits (ADR 0002)
- **Who.** Admins and Owners; an invitation to Owner only by Owners, as for revoking
- **The outcome of the last send is kept** on the invitation: `pending`, `sent` or `failed`, written by the background task that hands the email to the SMTP server, and only for the token that email carried. `sent` means the mail server accepted it, not that it arrived. Like a token's last use it is not a change to the record and gets no version
- **Without SMTP the inviter gets the link.** This amends ADR 0012, which refused invitations on an installation that sends no email. There the write that creates an invitation, or makes a new link for one, answers with the link once, for the inviter to pass on; the list never shows it. With SMTP the link is never shown, as before. The inviter of such an installation can already create accounts with any email (nothing confirms an address there), and can only invite to a role no higher than their own, so seeing the token gives them nothing they could not already do. The invitation stays bound to the invited email

### Activity

- **Audit events get a workspace.** `audit_events.workspace_id` is set by the handler from the organization, link or tag it already checked, never parsed from the event's text. Events of no workspace (sign-ins, account changes) leave it empty. Migration 0014 fills it for earlier events from their target, checking the action too, because a failed sign-in stores whatever was typed as its target
- **A few words of detail** are kept with each event as they were then (a member's email, a link's slug, a tag's name, which settings changed), so the log still reads after the member or link is gone. Earlier events have none
- **Who sees what.** `GET /api/v1/organizations/{id}/activity` is for the organization's Owners and Admins, lists only events with that organization's ID, newest first in pages, and answers `404` to non-members, site admins included. Members joining, leaving and being removed, role changes, ownership transfers, invitations created, sent again and revoked, links and tags created, changed, deleted and restored, imports, and changes of settings and logo are in it
- **No addresses.** The site admins' audit page shows the client address of each event. The organization's activity does not return it: a colleague's address is personal data that the people running the installation may need for abuse, and co-members do not. The site admins' log is unchanged, and still shows no detail and no workspace

### The logo

- **Bytes decide.** An upload is a PNG, JPEG or WebP image when its first bytes say so (`hywarp_links::logo::logo_type`, with table tests and the `logo` fuzz target): the PNG signature followed by its header chunk, the JPEG start marker, or a RIFF container holding WebP. The file name and the `Content-Type` of the upload are never read. SVG is refused like any other text: it is a document that can carry scripts
- **256 KiB at most.** The route reads one byte more than that and nothing beyond (`413`), so a file just over the cap gets the same message as a wrong type
- **The server never decodes it.** No image library reads untrusted bytes; only a browser decodes them, as an image
- **Stored in the database**, in the organization's row with the type the server found and the SHA-256 of the bytes. An installation's backup is its database (ADR 0002), a second place under `data/` would need its own backup, permissions and cleanup, and the cap keeps rows small. The bytes are selected only by the route that serves them. Each version of the organization keeps the hash, not the bytes
- **Served to members only**, by `GET /api/v1/organizations/{id}/logo`, with the stored type when it is one of the three constants (anything else is `404`), `X-Content-Type-Options: nosniff`, `Content-Security-Policy: default-src 'none'; sandbox`, `Cross-Origin-Resource-Policy: same-origin` and `Cache-Control: no-store`. The address carries the start of the hash, so a new logo is a new address. A logo is not public: an organization's membership is not, and a public image would say that an organization with a given ID exists
- **Shown** in the switcher and on the Organization page; without a logo an organization shows its initials, and Personal shows the product's mark
- **Not in emails.** Invitation emails are plain text, and an image in an email needs an address anyone can load. Emails keep the organization's name only

## Consequences

- ADR 0011: the switch is the sidebar's; Admins change the description and logo; ownership has a transfer
- ADR 0012: invitations work without SMTP, by a link shown once to the inviter; an invitation can be sent again instead of revoked and replaced; `GET .../members` and `GET .../invitations` answer pages
- `GET /api/v1/organizations/{id}/members` and `.../invitations` changed shape (`total`, `page`, `per_page` beside `items`); the dashboard is their only client so far
- Migration 0014 adds `description`, `logo`, `logo_type` and `logo_hash` to `workspaces`, `description` and `logo_hash` to `workspaces_history`, `sent_at` and `send_status` to `invitations`, and `workspace_id` and `detail` to `audit_events`, on both engines
- The role-by-action tests cover every new route for Owner, Admin, Member, Viewer, a non-member and a site admin without membership
- `organization` joins the reserved names: the page lives at `/organization`, so no link or organization can take that slug. `organizations` was reserved already
- A choice kept in the browser is lost with the browser's data, and then the dashboard opens in Personal
