import type { ShortLink, WorkspaceRole } from '@/api/types'

// Mirrors WorkspaceRole in crates/hywarp-db (ADR 0011). The server checks
// every request; these only decide which controls to show.

const RANK: Record<WorkspaceRole, number> = {
  viewer: 0,
  member: 1,
  admin: 2,
  owner: 3,
}

/** Whether this role creates links: everyone but viewers. */
export function canCreateLinks(role: WorkspaceRole): boolean {
  return RANK[role] >= RANK.member
}

/** Whether this role changes every link and sees deleted ones. */
export function canChangeAnyLink(role: WorkspaceRole): boolean {
  return RANK[role] >= RANK.admin
}

/** Whether `userId` in `role` may change `link`. */
export function canChangeLink(
  role: WorkspaceRole,
  link: Pick<ShortLink, 'created_by'>,
  userId: number | undefined
): boolean {
  return (
    canChangeAnyLink(role) ||
    (canCreateLinks(role) && userId !== undefined && link.created_by === userId)
  )
}

/** Roles from the highest down, the order a role picker lists them in. */
export const WORKSPACE_ROLES: readonly WorkspaceRole[] = [
  'owner',
  'admin',
  'member',
  'viewer',
]

/** Whether this role renames and deletes an organization: Owners. */
export function canManageOrganization(role: WorkspaceRole): boolean {
  return role === 'owner'
}

/** Whether this role changes the description and logo, and reads the activity: Admins and Owners. */
export function canEditProfile(role: WorkspaceRole): boolean {
  return RANK[role] >= RANK.admin
}

/** Whether this role manages members and invitations: Admins and Owners. */
export function canManageMembers(role: WorkspaceRole): boolean {
  return RANK[role] >= RANK.admin
}

/** The roles this role may grant or invite: none above its own. */
export function grantableRoles(role: WorkspaceRole): WorkspaceRole[] {
  return canManageMembers(role)
    ? WORKSPACE_ROLES.filter((granted) => RANK[granted] <= RANK[role])
    : []
}

/** Whether `role` may change or remove a member in `target`: not an Owner, unless an Owner. */
export function canChangeMember(
  role: WorkspaceRole,
  target: WorkspaceRole
): boolean {
  return canManageMembers(role) && (target !== 'owner' || role === 'owner')
}

/** Whether a member may be removed: anyone may leave; else as changing. */
export function canRemoveMember(
  role: WorkspaceRole,
  target: WorkspaceRole,
  isSelf: boolean
): boolean {
  return isSelf || canChangeMember(role, target)
}
