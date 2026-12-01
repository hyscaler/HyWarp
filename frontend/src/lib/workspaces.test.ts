import { describe, expect, it } from 'vitest'
import type { Workspace } from '@/api/types'
import {
  parseChoices,
  pickWorkspace,
  workspaceInitials,
  workspaceName,
} from './workspaces'

const workspace = (overrides: Partial<Workspace>): Workspace => ({
  id: 1,
  kind: 'personal',
  name: 'Personal',
  slug: null,
  role: 'owner',
  created_at: 1,
  description: '',
  logo: null,
  link_defaults: null,
  ...overrides,
})

const personal = workspace({})
const acme = workspace({
  id: 5,
  kind: 'organization',
  name: 'Acme Rockets',
  slug: 'acme',
  role: 'viewer',
})

describe('parseChoices', () => {
  it('reads a map of user IDs to workspace IDs', () => {
    expect(parseChoices('{"1":5,"22":7}')).toEqual({ '1': 5, '22': 7 })
    expect(parseChoices('{}')).toEqual({})
  })

  it('takes nothing, broken text or another shape for no choices', () => {
    expect(parseChoices(null)).toEqual({})
    expect(parseChoices('{')).toEqual({})
    expect(parseChoices('null')).toEqual({})
    expect(parseChoices('5')).toEqual({})
    expect(parseChoices('[5]')).toEqual({})
  })

  it('drops entries that are not IDs', () => {
    expect(
      parseChoices(
        '{"1":5,"0":5,"x":5,"01":5,"2":"5","3":0,"4":-1,"5":1.5,"6":null}'
      )
    ).toEqual({ '1': 5 })
  })
})

describe('pickWorkspace', () => {
  it('answers the chosen workspace while the user belongs to it', () => {
    expect(pickWorkspace([personal, acme], 5)).toBe(acme)
    expect(pickWorkspace([personal, acme], 1)).toBe(personal)
  })

  it('falls back to the personal workspace, first in the list', () => {
    expect(pickWorkspace([personal, acme], undefined)).toBe(personal)
    expect(pickWorkspace([personal, acme], 9)).toBe(personal)
  })

  it('answers nothing while there is no list', () => {
    expect(pickWorkspace([], 5)).toBeNull()
  })
})

describe('workspace names', () => {
  it('calls the personal workspace Personal and others by their name', () => {
    expect(workspaceName(workspace({ name: 'Renamed' }))).toBe('Personal')
    expect(workspaceName(acme)).toBe('Acme Rockets')
  })

  it('makes initials from the first two words, or two letters of one', () => {
    expect(workspaceInitials('Acme Rockets Inc')).toBe('AR')
    expect(workspaceInitials('  acme ')).toBe('AC')
    expect(workspaceInitials('é')).toBe('É')
    expect(workspaceInitials('😀 team')).toBe('😀T')
    expect(workspaceInitials('   ')).toBe('')
  })
})
