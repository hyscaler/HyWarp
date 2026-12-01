# 0026: API tokens that belong to an organization

- Status: Accepted
- Date: 2026-12-01

## Context

Personal API tokens act as their owner ([ADR 0011](0011-organizations.md)): a script that creates an organization's links with someone's personal token stops working when that person leaves, is removed, or has their account disabled, and everything it did is recorded as theirs. The owner asked for tokens that belong to the organization, managed by its Owners and Admins, with a role chosen when they are made, and whose actions appear in the organization's activity under the token's name.

## Decision

- **A table of their own**, `organization_tokens` (migration 0017, both engines): the organization, a name, the role (`admin`, `member` or `viewer`; never `owner`), the SHA-256 of the token, its first 16 characters, an optional expiry of up to ten years, the last use, authors, and `deleted_at`/`deleted_by`/`deleted_id` ([ADR 0009](0009-record-keeping.md)). `organization_tokens_history` keeps a version at creation and at revocation, never the hash. A separate table rather than a column on `api_tokens`: the personal token lookup cannot find an organization token, so no route that acts as a user can be reached with one by mistake
- **The token.** `hywarp-org_` and 32 random bytes in base64url, shown once in the answer that makes it. A personal token starts with `hywarp_` and its encoding has no `-`, so the two never mix up and leaked ones are easy to tell apart
- **Who manages them.** Owners and Admins list, create and revoke them under `/api/v1/organizations/{id}/tokens`, from a session only: a token never makes tokens. An Admin may make an Admin token, the highest role a token can have, which is no more than the Admin has. Revoking is for good; there is no restore
- **Where a token acts.** Only on its organization's links, tags and statistics: the link, CSV, history, statistics, analytics, QR and tag routes. These routes take an `Actor`, which is a person or a token, and the token's role in any other workspace is `404`, as a non-member's is. Every other route takes `Authed`, which answers an organization token with `403`: account and session routes, the workspace list, every organization route (settings, members, invitations, activity, link defaults, tokens), personal tokens and site admin routes. Organization management stays with people: a token that could invite members or make tokens would be a way to escalate that no one sees
- **The role is the token's, never its maker's.** A token keeps working when the person who made it leaves, is demoted or is deleted, which is the point of it. The organization alone decides: deleting the organization stops its tokens and restoring it starts them again, because the lookup joins the live organization; nothing is written to the tokens themselves
- **The token is the creator of its links.** Records keep authors as user IDs without a foreign key; a change by a token stores the token's ID negated (`-7` for token 7) in `created_by`, `updated_by`, `deleted_by` and `changed_by`, which no user ID can be. So the rule "a link can be changed by its creator or by an Admin or Owner" holds unchanged: a Member token changes the links it created and no others; a person who is a Member cannot change a token's links, as they cannot change a colleague's; Admins and Owners, and Admin tokens, change every link. A token's links stay with the organization after it is revoked, changeable by Admins and Owners
- **Activity.** Every action of a token is an audit event in its organization with `created_by` the negated ID, no email, and the token's name in the new `audit_events.token_name` column, as it was then. The Activity tab and the site admins' log show the name and say it is an API token. Creating and revoking a token are `org_token.created` and `org_token.revoked` events, by the person, with the token's name
- **Limits.** The same as personal tokens: `LINK_CREATE_PER_HOUR` links an hour, CSV rows included, counted per token, separately from any person. Last use is written at most once a minute and is not a change to the record

## Consequences

- `GET /api/v1/workspaces` refuses organization tokens; a script takes the organization's ID from the token's own JSON (`workspace_id`) or the dashboard
- The tests run every route family against a token of each role, and every token route against each role, a non-member and a site admin
- Negated IDs are a convention of the `*_by` columns; code that resolves an author to a user finds none for a token, which is what it should find
- A token's events carry the client address like any other; the organization's activity still never shows it ([ADR 0023](0023-organization-switcher-and-settings.md))
