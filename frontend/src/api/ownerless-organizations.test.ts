import { callOf, jsonResponse, mockFetch, noContent } from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { ownerlessApi } from './ownerless-organizations'

describe('ownerlessApi', () => {
  it('lists ownerless organizations and appoints an owner', async () => {
    const fetch = mockFetch(jsonResponse({ items: [] }), noContent())
    await expect(ownerlessApi.list()).resolves.toEqual({ items: [] })
    await ownerlessApi.appoint(5, 2)

    const calls = fetch.mock.calls.map((_, i) => callOf(fetch, i))
    expect(calls.map((c) => [c.init.method, c.url, c.body])).toEqual([
      ['GET', '/api/v1/admin/organizations/ownerless', undefined],
      ['POST', '/api/v1/admin/organizations/5/owner', { user_id: 2 }],
    ])
  })
})
