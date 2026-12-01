# 0011: Personal workspaces and organizations

- Status: Accepted; built, with the details in [ADR 0012](0012-organization-details.md); the switcher, the description and logo, and the transfer of ownership are in [ADR 0023](0023-organization-switcher-and-settings.md)
- Date: 2026-11-27

## Context

HyWarp serves individuals and teams. A team needs shared links, its own members and roles within it, while one person may work for several teams and keep links of their own. The template's accounts have two site-wide roles (admin and member) and no grouping.

Letting a sign-up join an existing organization by naming it would let any stranger into it.

## Decision

- **Workspaces.** Every short link belongs to exactly one workspace: a user's personal workspace or an organization. Every user has a personal workspace, made with the account, which only they can reach
- **Membership.** A user belongs to any number of organizations and switches between them and their personal workspace in the dashboard
- **Sign-up.** A visitor signs up as an individual (a personal workspace only) or as an organization: the organization is created with them as its Owner. An organization name or slug already taken is refused; the visitor is told to ask that organization for an invitation, without revealing more about it
- **Joining is by invitation only.** An Owner or Admin invites by email; the invitation is single-use, expires, and is bound to that email. Accepting needs a signed-in account with that verified email (sign-up from the invitation link verifies it). No domain auto-join and no join requests
- **Organization roles**, one per membership:

  | Role | Can |
  | --- | --- |
  | Owner | Everything an Admin can, plus rename, delete or transfer the organization and manage Owners. Every organization keeps at least one Owner |
  | Admin | Invite and remove members, change roles below Owner, organization settings; create, edit and delete any link |
  | Member | Create links; edit and delete the links they created; read every link and its statistics |
  | Viewer | Read links and their statistics |

- **Link changes.** A link can be edited or deleted by its creator (while still a Member or above in that organization) or by an Admin or Owner. This relies on `created_by` (ADR 0009, authors option)
- **Site roles stay separate.** The template's site-wide admin role manages users and organizations (for example suspending one for abuse) but grants no access to an organization's links. A site admin who needs that must be a member like anyone else
- **Every query is scoped.** Every query on links and memberships filters by the workspace and checks the caller's role in it on the server; the frontend's hiding of controls is a convenience, never the check. Organization data follows ADR 0009: authors, soft deletes and history, with membership and role changes in the audit log
- **API tokens act as their owner** within a workspace they name, with the owner's role there; a token never reaches beyond its owner's memberships. Tokens that belong to an organization instead act with a role of their own in that organization only ([ADR 0026](0026-organization-tokens.md))

## Consequences

- Tests cover each role against each action, including the negative cases (a Viewer editing, a Member editing another's link, a site admin reading an organization's links, an expired or reused invitation), at the usual 100% bar
- Leaving or removal does not delete a member's links: they stay with the organization, changeable by Admins and Owners
- Custom roles, domain-based joining and join requests are left out; adding one later is a new ADR
