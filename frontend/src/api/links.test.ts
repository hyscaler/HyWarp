import { callOf, jsonResponse, mockFetch, noContent } from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { linksApi, workspacesApi } from './links'

const page = { items: [], total: 0, page: 1, per_page: 20 }

describe('linksApi', () => {
  it('calls every link endpoint as documented', async () => {
    const fetch = mockFetch(
      jsonResponse({ items: [] }),
      jsonResponse(page),
      jsonResponse(page),
      jsonResponse({ id: 1 }, 201),
      jsonResponse({ id: 1 }),
      noContent(),
      jsonResponse(page),
      jsonResponse({ id: 1 }),
      jsonResponse({ items: [] }),
      jsonResponse({ total: 0 }),
      jsonResponse({ total: 0 }),
      jsonResponse({ total: 0 })
    )
    await workspacesApi.list()
    await linksApi.list(4, {
      q: ' Launch post ',
      tag: ' Promo ',
      page: 2.7,
      perPage: 500,
    })
    await linksApi.list(4, { q: '  ', tag: ' ', page: -1, perPage: 0 })
    await linksApi.create(4, { target_url: 'https://e.com', slug: 'go' })
    await linksApi.update(1, { title: 'New', expires_at: null, disabled: true })
    await linksApi.remove(1)
    await linksApi.deleted(4, 1, 10)
    await linksApi.restore(1)
    await linksApi.history(1)
    await linksApi.stats(1, 30)
    await linksApi.stats(1, 0.4)
    await linksApi.stats(1, 99999)

    const calls = fetch.mock.calls.map((_, i) => callOf(fetch, i))
    expect(calls.map((c) => [c.init.method, c.url])).toEqual([
      ['GET', '/api/v1/workspaces'],
      [
        'GET',
        '/api/v1/workspaces/4/links?page=2&per_page=100&q=Launch+post&tag=Promo',
      ],
      ['GET', '/api/v1/workspaces/4/links?page=1&per_page=1'],
      ['POST', '/api/v1/workspaces/4/links'],
      ['PATCH', '/api/v1/links/1'],
      ['DELETE', '/api/v1/links/1'],
      ['GET', '/api/v1/workspaces/4/links/deleted?page=1&per_page=10'],
      ['POST', '/api/v1/links/1/restore'],
      ['GET', '/api/v1/links/1/history'],
      ['GET', '/api/v1/links/1/stats?days=30'],
      ['GET', '/api/v1/links/1/stats?days=1'],
      ['GET', '/api/v1/links/1/stats?days=366'],
    ])
    expect(linksApi.qrUrl(7, 1700000000.9)).toBe(
      '/api/v1/links/7/qr.svg?v=1700000000'
    )
    expect(calls[3]?.body).toEqual({ target_url: 'https://e.com', slug: 'go' })
    expect(calls[4]?.body).toEqual({
      title: 'New',
      expires_at: null,
      disabled: true,
    })
  })
})
