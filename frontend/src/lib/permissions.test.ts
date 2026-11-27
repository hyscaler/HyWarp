import { describe, expect, it } from 'vitest'
import type { WorkspaceRole } from '@/api/types'
import { canChangeAnyLink, canChangeLink, canCreateLinks } from './permissions'

describe('workspace permissions', () => {
  // Who may create links, change any link, change their own and change
  // someone else's: the same table as the server's.
  const table: [WorkspaceRole, boolean, boolean, boolean, boolean][] = [
    ['owner', true, true, true, true],
    ['admin', true, true, true, true],
    ['member', true, false, true, false],
    ['viewer', false, false, false, false],
  ]

  it.each(table)('%s', (role, create, any, own, others) => {
    expect(canCreateLinks(role)).toBe(create)
    expect(canChangeAnyLink(role)).toBe(any)
    expect(canChangeLink(role, { created_by: 1 }, 1)).toBe(own)
    expect(canChangeLink(role, { created_by: 2 }, 1)).toBe(others)
    // No known user, or no recorded creator: admins and owners only.
    expect(canChangeLink(role, { created_by: 1 }, undefined)).toBe(any)
    expect(canChangeLink(role, { created_by: null }, 1)).toBe(any)
  })
})
