import {
  callOf,
  jsonResponse,
  makeSession,
  mockFetch,
  noContent,
  problemResponse,
} from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { useAuthStore } from '@/stores/auth-store'
import { linksApi, workspacesApi } from './links'

const page = { items: [], total: 0, page: 1, per_page: 20 }

describe('linksApi.importCsv', () => {
  it('posts the file as it is, with the CSRF token', async () => {
    useAuthStore.getState().setSession(makeSession())
    const fetch = mockFetch(jsonResponse({ created: 2 }, 201))
    const file = new Blob(['target_url\nhttps://e.com\n'], { type: 'text/csv' })
    await expect(linksApi.importCsv(4, file)).resolves.toEqual({ created: 2 })
    const call = callOf(fetch)
    expect([call.init.method, call.url]).toEqual([
      'POST',
      '/api/v1/workspaces/4/links.csv',
    ])
    expect(call.init.body).toBe(file)
    expect(call.headers['Content-Type']).toBe('text/csv')
    expect(call.headers['X-CSRF-Token']).toBe('csrf-1')
  })

  it('carries the rows of a refused file', async () => {
    const rows = [{ row: 2, column: 'slug', message: 'is taken' }]
    mockFetch(problemResponse(422, { detail: 'Nothing was imported.', rows }))
    const error = await linksApi.importCsv(4, 'x').catch((e: unknown) => e)
    expect(error).toMatchObject({ status: 422, rows })
  })
})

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
    const range = { from: '2023-10-16', to: '2023-11-14' }
    await linksApi.analytics(1, range)
    await linksApi.clicks(1, range, null)
    await linksApi.clicks(1, range, 41.9)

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
      ['GET', '/api/v1/links/1/analytics?from=2023-10-16&to=2023-11-14'],
      ['GET', '/api/v1/links/1/clicks?from=2023-10-16&to=2023-11-14'],
      ['GET', '/api/v1/links/1/clicks?from=2023-10-16&to=2023-11-14&before=41'],
    ])
    expect(linksApi.clicksExportUrl(7, range)).toBe(
      '/api/v1/links/7/clicks.csv?from=2023-10-16&to=2023-11-14'
    )
    expect(linksApi.qrUrl(7, 1700000000.9)).toBe(
      '/api/v1/links/7/qr.svg?v=1700000000'
    )
    expect(linksApi.exportUrl(4)).toBe('/api/v1/workspaces/4/links.csv')
    expect(calls[3]?.body).toEqual({ target_url: 'https://e.com', slug: 'go' })
    expect(calls[4]?.body).toEqual({
      title: 'New',
      expires_at: null,
      disabled: true,
    })
  })
})

describe('workspacesApi.summary', () => {
  it('asks for a whole number of days within the bounds', async () => {
    const fetch = mockFetch(
      jsonResponse({ links: 0 }),
      jsonResponse({ links: 0 }),
      jsonResponse({ links: 0 })
    )
    await workspacesApi.summary(4, 30)
    await workspacesApi.summary(4, 0.5)
    await workspacesApi.summary(4, 1000)
    expect(callOf(fetch, 0).url).toBe('/api/v1/workspaces/4/summary?days=30')
    expect(callOf(fetch, 1).url).toBe('/api/v1/workspaces/4/summary?days=1')
    expect(callOf(fetch, 2).url).toBe('/api/v1/workspaces/4/summary?days=366')
  })
})

describe('linksApi.get', () => {
  it('reads one link', async () => {
    const fetch = mockFetch(jsonResponse({ id: 7, mobile_only: true }))
    const link = await linksApi.get(7)
    expect(link.mobile_only).toBe(true)
    const call = callOf(fetch)
    expect([call.init.method, call.url]).toEqual(['GET', '/api/v1/links/7'])
  })
})
