# 0012: Organization details

- Status: Accepted
- Date: 2026-11-28

## Context

[ADR 0011](0011-organizations.md) decided personal workspaces, organizations, invitation-only joining and the four roles. Building them needed a few more decisions: what a slug may be, how invitations travel and how long they last, what happens at sign-up, and where the record-keeping rules of [ADR 0009](0009-record-keeping.md) fit memberships and invitations.

## Decision

- **Slugs.** 3 to 40 lower-case letters, digits or `-`, starting and ending with a letter or digit, unique among live workspaces, never one of the reserved link slugs (so a slug can name a path later). Without one, the slug is made from the name
- **Sign-up.** The form takes an optional organization name (and slug); the organization is created in the same write as the account, the new user its Owner. A slug already taken is refused with a field error, never joined. A sign-up that carries an invitation for the same email starts confirmed, joins in the same write and is signed in at once, with SMTP too: the link already proved the address
- **Invitations travel by email only.** The token (32 random bytes) is stored as its SHA-256 and never shown to the inviter, so only the inbox can use it. Without SMTP there are no invitations (`409`); an installation without email has unconfirmed addresses anyway, so binding an invitation to one would mean nothing
- **An invitation lasts a week** and is used once. Accepting needs a signed-in account whose confirmed email equals the invited one; the database checks that again in the write. A second invitation to an email with one still pending is refused until the first is revoked or expires. Each user sends at most 20 per 15 minutes, so an organization is not a way to send email in bulk
- **Roles granted.** Admins and Owners invite and change roles up to their own; only Owners grant Owner, change or remove an Owner, or revoke an invitation to Owner. A role change or removal that would leave an organization without an Owner whose account is live is refused by the write itself
- **Owner changes run one at a time per organization.** Under PostgreSQL's READ COMMITTED, two Owners demoting or removing each other at once would each count the other as an Owner, and both writes would succeed. So a role change or removal first locks the organization's row with a write that changes nothing (`UPDATE workspaces SET updated_at = updated_at WHERE id = $1`), inside the same transaction; a concurrent change to the same organization waits for it, and its next statement counts what the first one committed. The statement is portable (ADR 0004) and harmless on SQLite, which writes one at a time anyway. A serializable transaction with retries would do the same with more code and a retry loop to test
- **Record keeping.** Memberships get an ID and soft removal (`deleted_at`, `deleted_by`, `deleted_id`, so a removed member can be invited again), and `workspaces`, `workspace_members` and `invitations` each keep a `_history` of every change, the token never included. Revoking an invitation is its soft delete
- **No restore for memberships and invitations.** A removed member or one who left comes back through a new invitation, which they accept themselves: restoring would put someone back into an organization without their consent. A revoked invitation is replaced by a new one, with a new token and a new week. Organizations themselves are restored by their Owners
- **Deleted organizations** keep their memberships, so their Owners can see and restore them; everyone else sees nothing, and their links do not redirect

## Consequences

- Organization routes, members and invitations are in [docs/API.md](../API.md); every one answers `404` to anyone who is not a member, site admins included
- Deleting a user account does not touch their memberships; an organization whose only Owner is deleted keeps its other members but nobody who can manage Owners. A site admin tool for that is left for later
