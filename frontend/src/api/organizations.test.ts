import { callOf, jsonResponse, mockFetch, noContent } from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import {
  invitationsApi,
  LOGO_MAX_BYTES,
  LOGO_TYPES,
  organizationsApi,
} from './organizations'

describe('organizationsApi', () => {
  it('calls every organization endpoint as documented', async () => {
    const page = { items: [], total: 0, page: 1, per_page: 20 }
    const fetch = mockFetch(
      jsonResponse({ id: 5 }, 201),
      jsonResponse({ items: [] }),
      jsonResponse({ id: 5 }),
      jsonResponse({ id: 5 }),
      noContent(),
      jsonResponse({ id: 5 }),
      jsonResponse({ items: [] }),
      jsonResponse(page),
      jsonResponse({ user_id: 2 }),
      noContent(),
      jsonResponse({ items: [] }),
      jsonResponse(page),
      jsonResponse({ id: 9 }, 201),
      noContent(),
      jsonResponse({ id: 9 }),
      jsonResponse(page),
      noContent(),
      jsonResponse({ id: 5 })
    )
    await organizationsApi.create({ name: 'Acme', slug: 'acme' })
    await organizationsApi.deleted()
    await organizationsApi.get(5)
    await organizationsApi.update(5, { description: 'Rockets' })
    await organizationsApi.remove(5)
    await organizationsApi.restore(5)
    await organizationsApi.history(5)
    await organizationsApi.members(5, { q: '', page: 1, perPage: 20 })
    await organizationsApi.setRole(5, 2, 'admin')
    await organizationsApi.removeMember(5, 2)
    await organizationsApi.membersHistory(5)
    await organizationsApi.invitations(5, 2, 20)
    await organizationsApi.invite(5, { email: 'a@example.com', role: 'member' })
    await organizationsApi.revokeInvitation(5, 9)
    await organizationsApi.resendInvitation(5, 9)
    await organizationsApi.activity(5, 3, 50)
    await organizationsApi.removeLogo(5)
    await organizationsApi.transfer(5, 2)

    const calls = fetch.mock.calls.map((_, i) => callOf(fetch, i))
    expect(calls.map((c) => [c.init.method, c.url])).toEqual([
      ['POST', '/api/v1/organizations'],
      ['GET', '/api/v1/organizations/deleted'],
      ['GET', '/api/v1/organizations/5'],
      ['PATCH', '/api/v1/organizations/5'],
      ['DELETE', '/api/v1/organizations/5'],
      ['POST', '/api/v1/organizations/5/restore'],
      ['GET', '/api/v1/organizations/5/history'],
      ['GET', '/api/v1/organizations/5/members?page=1&per_page=20'],
      ['PATCH', '/api/v1/organizations/5/members/2'],
      ['DELETE', '/api/v1/organizations/5/members/2'],
      ['GET', '/api/v1/organizations/5/members/history'],
      ['GET', '/api/v1/organizations/5/invitations?page=2&per_page=20'],
      ['POST', '/api/v1/organizations/5/invitations'],
      ['DELETE', '/api/v1/organizations/5/invitations/9'],
      ['POST', '/api/v1/organizations/5/invitations/9/resend'],
      ['GET', '/api/v1/organizations/5/activity?page=3&per_page=50'],
      ['DELETE', '/api/v1/organizations/5/logo'],
      ['POST', '/api/v1/organizations/5/transfer'],
    ])
    expect(calls[0]?.body).toEqual({ name: 'Acme', slug: 'acme' })
    expect(calls[3]?.body).toEqual({ description: 'Rockets' })
    expect(calls[8]?.body).toEqual({ role: 'admin' })
    expect(calls[12]?.body).toEqual({ email: 'a@example.com', role: 'member' })
    expect(calls[14]?.body).toBeUndefined()
    expect(calls[17]?.body).toEqual({ user_id: 2 })
  })

  it('searches members and keeps pages within bounds', async () => {
    const fetch = mockFetch(
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] })
    )
    await organizationsApi.members(5, { q: ' ada b ', page: 0, perPage: 500 })
    await organizationsApi.invitations(5, 2.9, 0)
    await organizationsApi.activity(5, -3, 7.5)
    expect(fetch.mock.calls.map((_, i) => callOf(fetch, i).url)).toEqual([
      '/api/v1/organizations/5/members?page=1&per_page=100&q=ada+b',
      '/api/v1/organizations/5/invitations?page=2&per_page=1',
      '/api/v1/organizations/5/activity?page=1&per_page=7',
    ])
  })

  it('uploads a logo as the bytes of the file', async () => {
    const fetch = mockFetch(jsonResponse({ id: 5, logo: '/logo' }))
    const file = new Blob(['png'], { type: 'image/png' })
    const saved = await organizationsApi.setLogo(5, file)
    expect(saved).toEqual({ id: 5, logo: '/logo' })
    const call = callOf(fetch, 0)
    expect([call.init.method, call.url]).toEqual([
      'PUT',
      '/api/v1/organizations/5/logo',
    ])
    expect(call.init.body).toBe(file)
    expect(call.headers['Content-Type']).toBe('application/octet-stream')
    expect(LOGO_MAX_BYTES).toBe(262_144)
    expect(LOGO_TYPES).toEqual(['image/png', 'image/jpeg', 'image/webp'])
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
