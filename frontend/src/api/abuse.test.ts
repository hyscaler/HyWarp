import { callOf, jsonResponse, mockFetch, noContent } from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { blockedHostsApi, takedownsApi } from './abuse'

describe('abuse apis', () => {
  it('call every endpoint as documented', async () => {
    const fetch = mockFetch(
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] }),
      jsonResponse({ id: 1 }, 201),
      noContent(),
      jsonResponse({ id: 1 }),
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] }),
      jsonResponse({ id: 2 }, 201),
      noContent(),
      jsonResponse({ id: 2 }),
      jsonResponse({ items: [] })
    )
    await blockedHostsApi.list()
    await blockedHostsApi.deleted()
    await blockedHostsApi.create({ pattern: 'evil.example', reason: 'spam' })
    await blockedHostsApi.remove(1)
    await blockedHostsApi.restore(1)
    await blockedHostsApi.history(1)
    await takedownsApi.list()
    await takedownsApi.lifted()
    await takedownsApi.create({ slug: 'go', reason: 'phishing' })
    await takedownsApi.lift(2)
    await takedownsApi.restore(2)
    await takedownsApi.history(2)

    const calls = fetch.mock.calls.map((_, i) => callOf(fetch, i))
    expect(calls.map((c) => [c.init.method, c.url])).toEqual([
      ['GET', '/api/v1/admin/blocked-hosts'],
      ['GET', '/api/v1/admin/blocked-hosts/deleted'],
      ['POST', '/api/v1/admin/blocked-hosts'],
      ['DELETE', '/api/v1/admin/blocked-hosts/1'],
      ['POST', '/api/v1/admin/blocked-hosts/1/restore'],
      ['GET', '/api/v1/admin/blocked-hosts/1/history'],
      ['GET', '/api/v1/admin/takedowns'],
      ['GET', '/api/v1/admin/takedowns/lifted'],
      ['POST', '/api/v1/admin/takedowns'],
      ['DELETE', '/api/v1/admin/takedowns/2'],
      ['POST', '/api/v1/admin/takedowns/2/restore'],
      ['GET', '/api/v1/admin/takedowns/2/history'],
    ])
    expect(calls[2]?.body).toEqual({ pattern: 'evil.example', reason: 'spam' })
    expect(calls[8]?.body).toEqual({ slug: 'go', reason: 'phishing' })
  })
})
