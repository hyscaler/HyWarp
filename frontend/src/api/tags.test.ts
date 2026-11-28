import { callOf, jsonResponse, mockFetch, noContent } from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { tagsApi } from './tags'

describe('tagsApi', () => {
  it('calls every tag endpoint as documented', async () => {
    const fetch = mockFetch(
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] }),
      jsonResponse({ id: 1 }, 201),
      jsonResponse({ id: 1 }),
      noContent(),
      jsonResponse({ id: 1 })
    )
    await tagsApi.list(4)
    await tagsApi.deleted(4)
    await tagsApi.create(4, 'Promo')
    await tagsApi.rename(1, 'PROMO')
    await tagsApi.remove(1)
    await tagsApi.restore(1)

    const calls = fetch.mock.calls.map((_, i) => callOf(fetch, i))
    expect(calls.map((c) => [c.init.method, c.url])).toEqual([
      ['GET', '/api/v1/workspaces/4/tags'],
      ['GET', '/api/v1/workspaces/4/tags/deleted'],
      ['POST', '/api/v1/workspaces/4/tags'],
      ['PATCH', '/api/v1/tags/1'],
      ['DELETE', '/api/v1/tags/1'],
      ['POST', '/api/v1/tags/1/restore'],
    ])
    expect(calls[2]?.body).toEqual({ name: 'Promo' })
    expect(calls[3]?.body).toEqual({ name: 'PROMO' })
  })
})
