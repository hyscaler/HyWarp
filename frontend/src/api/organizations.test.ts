import { callOf, jsonResponse, mockFetch, noContent } from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { invitationsApi, organizationsApi } from './organizations'

describe('organizationsApi', () => {
  it('calls every organization endpoint as documented', async () => {
    const fetch = mockFetch(
      jsonResponse({ id: 5 }, 201),
      jsonResponse({ items: [] }),
      jsonResponse({ id: 5 }),
      jsonResponse({ id: 5 }),
      noContent(),
      jsonResponse({ id: 5 }),
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] }),
      jsonResponse({ user_id: 2 }),
      noContent(),
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] }),
      jsonResponse({ id: 9 }, 201),
      noContent()
    )
    await organizationsApi.create({ name: 'Acme', slug: 'acme' })
    await organizationsApi.deleted()
    await organizationsApi.get(5)
    await organizationsApi.update(5, { name: 'Acme Inc' })
    await organizationsApi.remove(5)
    await organizationsApi.restore(5)
    await organizationsApi.history(5)
    await organizationsApi.members(5)
    await organizationsApi.setRole(5, 2, 'admin')
    await organizationsApi.removeMember(5, 2)
    await organizationsApi.membersHistory(5)
    await organizationsApi.invitations(5)
    await organizationsApi.invite(5, { email: 'a@example.com', role: 'member' })
    await organizationsApi.revokeInvitation(5, 9)

    const calls = fetch.mock.calls.map((_, i) => callOf(fetch, i))
    expect(calls.map((c) => [c.init.method, c.url])).toEqual([
      ['POST', '/api/v1/organizations'],
      ['GET', '/api/v1/organizations/deleted'],
      ['GET', '/api/v1/organizations/5'],
      ['PATCH', '/api/v1/organizations/5'],
      ['DELETE', '/api/v1/organizations/5'],
      ['POST', '/api/v1/organizations/5/restore'],
      ['GET', '/api/v1/organizations/5/history'],
      ['GET', '/api/v1/organizations/5/members'],
      ['PATCH', '/api/v1/organizations/5/members/2'],
      ['DELETE', '/api/v1/organizations/5/members/2'],
      ['GET', '/api/v1/organizations/5/members/history'],
      ['GET', '/api/v1/organizations/5/invitations'],
      ['POST', '/api/v1/organizations/5/invitations'],
      ['DELETE', '/api/v1/organizations/5/invitations/9'],
    ])
    expect(calls[0]?.body).toEqual({ name: 'Acme', slug: 'acme' })
    expect(calls[3]?.body).toEqual({ name: 'Acme Inc' })
    expect(calls[8]?.body).toEqual({ role: 'admin' })
    expect(calls[12]?.body).toEqual({ email: 'a@example.com', role: 'member' })
  })
})

describe('invitationsApi', () => {
  it('looks an invitation up and accepts it by its token', async () => {
    const fetch = mockFetch(
      jsonResponse({ registered: true }),
      jsonResponse({ id: 5 })
    )
    await invitationsApi.lookup('tok')
    await invitationsApi.accept('tok')
    const calls = fetch.mock.calls.map((_, i) => callOf(fetch, i))
    expect(calls.map((c) => [c.init.method, c.url, c.body])).toEqual([
      ['POST', '/api/v1/invitations/lookup', { token: 'tok' }],
      ['POST', '/api/v1/invitations/accept', { token: 'tok' }],
    ])
  })
})
