import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  noContent,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { queryKeys } from '@/lib/query-keys'
import {
  useAllTokens,
  useCreateOrganizationToken,
  useCreateToken,
  useOrganizationTokens,
  useRevokeOrganizationToken,
  useMyTokens,
  useRevokeToken,
} from './use-tokens'

const token = {
  id: 3,
  user_id: 1,
  user_email: 'a@example.com',
  name: 'Deploy',
  prefix: 'hywarp_abcdef',
  created_at: 5,
  last_used_at: null,
  expires_at: null,
}

describe('token hooks', () => {
  it('list the own tokens and everyone’s', async () => {
    const fetch = mockFetch(
      jsonResponse({ items: [token] }),
      jsonResponse({ items: [token] })
    )
    const wrapper = wrapperFor(makeQueryClient())
    const mine = renderHook(() => useMyTokens(), { wrapper })
    await waitFor(() => expect(mine.result.current.data?.items).toHaveLength(1))
    const all = renderHook(() => useAllTokens(), { wrapper })
    await waitFor(() => expect(all.result.current.data?.items).toHaveLength(1))
    expect(callOf(fetch, 0).url).toBe('/api/v1/me/tokens')
    expect(callOf(fetch, 1).url).toBe('/api/v1/tokens')
  })

  it('create and revoke, refreshing the lists', async () => {
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.myTokens, { items: [] })
    const fetch = mockFetch(
      jsonResponse({ ...token, token: 'hywarp_secret' }, 201),
      noContent(),
      noContent()
    )
    const wrapper = wrapperFor(queryClient)
    const create = renderHook(() => useCreateToken(), { wrapper })
    const made = await act(() =>
      create.result.current.mutateAsync({ name: 'Deploy', expiresInDays: 30 })
    )
    expect(made.token).toBe('hywarp_secret')
    expect(callOf(fetch, 0)).toMatchObject({
      url: '/api/v1/me/tokens',
      body: { name: 'Deploy', expires_in_days: 30 },
    })
    expect(queryClient.getQueryState(queryKeys.myTokens)?.isInvalidated).toBe(
      true
    )
    const mine = renderHook(() => useRevokeToken('mine'), { wrapper })
    await act(() => mine.result.current.mutateAsync(3))
    const any = renderHook(() => useRevokeToken('any'), { wrapper })
    await act(() => any.result.current.mutateAsync(4))
    expect(callOf(fetch, 1)).toMatchObject({
      url: '/api/v1/me/tokens/3',
      init: { method: 'DELETE' },
    })
    expect(callOf(fetch, 2).url).toBe('/api/v1/tokens/4')
  })

  it('list, create and revoke the tokens of an organization', async () => {
    const queryClient = makeQueryClient()
    const orgToken = {
      id: 8,
      workspace_id: 5,
      name: 'Deploy',
      role: 'member',
      prefix: 'hywarp-org_ab',
      created_at: 5,
      created_by: 1,
      last_used_at: null,
      expires_at: null,
    }
    const fetch = mockFetch(
      jsonResponse({ items: [orgToken] }),
      jsonResponse({ ...orgToken, token: 'hywarp-org_secret' }, 201),
      jsonResponse({ items: [orgToken] }),
      noContent(),
      jsonResponse({ items: [] })
    )
    const wrapper = wrapperFor(queryClient)
    const list = renderHook(() => useOrganizationTokens(5, true), { wrapper })
    await waitFor(() => expect(list.result.current.data?.items).toHaveLength(1))
    expect(callOf(fetch, 0).url).toBe('/api/v1/organizations/5/tokens')
    const create = renderHook(() => useCreateOrganizationToken(5), { wrapper })
    const made = await act(() =>
      create.result.current.mutateAsync({
        name: 'Deploy',
        role: 'member',
        expires_in_days: null,
      })
    )
    expect(made.token).toBe('hywarp-org_secret')
    expect(callOf(fetch, 1)).toMatchObject({
      url: '/api/v1/organizations/5/tokens',
      body: { name: 'Deploy', role: 'member', expires_in_days: null },
    })
    expect(callOf(fetch, 2).url).toBe('/api/v1/organizations/5/tokens')
    const revoke = renderHook(() => useRevokeOrganizationToken(5), { wrapper })
    await act(() => revoke.result.current.mutateAsync(8))
    await waitFor(() => expect(list.result.current.data?.items).toHaveLength(0))
    expect(callOf(fetch, 3)).toMatchObject({
      url: '/api/v1/organizations/5/tokens/8',
      init: { method: 'DELETE' },
    })
  })

  it('wait for permission to list the tokens of an organization', () => {
    const fetch = mockFetch()
    const list = renderHook(() => useOrganizationTokens(5, false), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    expect(list.result.current.fetchStatus).toBe('idle')
    expect(fetch).not.toHaveBeenCalled()
  })
})
