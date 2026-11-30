import { describe, expect, it } from 'vitest'
import type { WorkspaceRole } from '@/api/types'
import {
  canChangeAnyLink,
  canChangeLink,
  canChangeMember,
  canCreateLinks,
  canEditProfile,
  canManageMembers,
  canManageOrganization,
  canRemoveMember,
  grantableRoles,
} from './permissions'

describe('organization permissions', () => {
  it('lets Admins and Owners change the description and logo', () => {
    expect(canEditProfile('owner')).toBe(true)
    expect(canEditProfile('admin')).toBe(true)
    expect(canEditProfile('member')).toBe(false)
    expect(canEditProfile('viewer')).toBe(false)
  })

  it('lets only Owners manage the organization itself', () => {
    expect(canManageOrganization('owner')).toBe(true)
    expect(canManageOrganization('admin')).toBe(false)
    expect(canManageOrganization('member')).toBe(false)
    expect(canManageOrganization('viewer')).toBe(false)
  })

  it('lets Admins and Owners manage members and grant up to their own role', () => {
    expect(canManageMembers('owner')).toBe(true)
    expect(canManageMembers('admin')).toBe(true)
    expect(canManageMembers('member')).toBe(false)
    expect(canManageMembers('viewer')).toBe(false)
    expect(grantableRoles('owner')).toEqual([
      'owner',
      'admin',
      'member',
      'viewer',
    ])
    expect(grantableRoles('admin')).toEqual(['admin', 'member', 'viewer'])
    expect(grantableRoles('member')).toEqual([])
    expect(grantableRoles('viewer')).toEqual([])
  })

  it('keeps Owners out of reach of Admins, and lets anyone leave', () => {
    expect(canChangeMember('owner', 'owner')).toBe(true)
    expect(canChangeMember('admin', 'owner')).toBe(false)
    expect(canChangeMember('admin', 'admin')).toBe(true)
    expect(canChangeMember('member', 'viewer')).toBe(false)
    expect(canRemoveMember('admin', 'owner', false)).toBe(false)
    expect(canRemoveMember('admin', 'member', false)).toBe(true)
    expect(canRemoveMember('viewer', 'viewer', true)).toBe(true)
    expect(canRemoveMember('member', 'viewer', false)).toBe(false)
  })
})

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
