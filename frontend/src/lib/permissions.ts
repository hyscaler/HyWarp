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
