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
  useBlockHost,
  useBlockedHostHistory,
  useBlockedHosts,
  useDeletedBlockedHosts,
  useLiftTakedown,
  useLiftedTakedowns,
  useRestoreBlockedHost,
  useRestoreTakedown,
  useTakeDown,
  useTakedownHistory,
  useTakedowns,
  useUnblockHost,
} from './use-abuse'

const empty = { items: [] }

function calls(fetch: ReturnType<typeof mockFetch>) {
  return fetch.mock.calls.map((_, i) => [
    callOf(fetch, i).init.method,
    callOf(fetch, i).url,
  ])
}

describe('abuse hooks', () => {
  it('read blocked hosts, takedowns and their history', async () => {
    const fetch = mockFetch(
      jsonResponse(empty),
      jsonResponse(empty),
      jsonResponse(empty),
      jsonResponse(empty),
      jsonResponse(empty),
      jsonResponse(empty)
    )
    const wrapper = wrapperFor(makeQueryClient())
    const hooks: (() => { isSuccess: boolean })[] = [
      () => useBlockedHosts(),
      () => useDeletedBlockedHosts(),
      () => useBlockedHostHistory(3),
      () => useTakedowns(),
      () => useLiftedTakedowns(),
      () => useTakedownHistory(5),
    ]
    for (const hook of hooks) {
      const { result } = renderHook(hook, { wrapper })
      await waitFor(() => expect(result.current.isSuccess).toBe(true))
    }
    expect(calls(fetch)).toEqual([
      ['GET', '/api/v1/admin/blocked-hosts'],
      ['GET', '/api/v1/admin/blocked-hosts/deleted'],
      ['GET', '/api/v1/admin/blocked-hosts/3/history'],
      ['GET', '/api/v1/admin/takedowns'],
      ['GET', '/api/v1/admin/takedowns/lifted'],
      ['GET', '/api/v1/admin/takedowns/5/history'],
    ])
  })

  it('write blocked hosts and refresh both lists', async () => {
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.liveBlockedHosts, empty)
    queryClient.setQueryData(queryKeys.deletedBlockedHosts, empty)
    const fetch = mockFetch(
      jsonResponse({ id: 1 }, 201),
      noContent(),
      jsonResponse({ id: 1 })
    )
    const wrapper = wrapperFor(queryClient)
    const block = renderHook(() => useBlockHost(), { wrapper })
    await act(() =>
      block.result.current.mutateAsync({ pattern: 'evil.example' })
    )
    expect(
      queryClient.getQueryState(queryKeys.liveBlockedHosts)?.isInvalidated
    ).toBe(true)
    expect(
      queryClient.getQueryState(queryKeys.deletedBlockedHosts)?.isInvalidated
    ).toBe(true)
    const unblock = renderHook(() => useUnblockHost(), { wrapper })
    await act(() => unblock.result.current.mutateAsync(1))
    const restore = renderHook(() => useRestoreBlockedHost(), { wrapper })
    await act(() => restore.result.current.mutateAsync(1))
    expect(calls(fetch)).toEqual([
      ['POST', '/api/v1/admin/blocked-hosts'],
      ['DELETE', '/api/v1/admin/blocked-hosts/1'],
      ['POST', '/api/v1/admin/blocked-hosts/1/restore'],
    ])
  })

  it('write takedowns and refresh them and every list of links', async () => {
    const queryClient = makeQueryClient()
    const links = queryKeys.linksPage(4, '', '', 1, 20)
    queryClient.setQueryData(queryKeys.liveTakedowns, empty)
    queryClient.setQueryData(links, empty)
    const fetch = mockFetch(
      jsonResponse({ id: 2 }, 201),
      noContent(),
      jsonResponse({ id: 2 })
    )
    const wrapper = wrapperFor(queryClient)
    const takeDown = renderHook(() => useTakeDown(), { wrapper })
    await act(() =>
      takeDown.result.current.mutateAsync({ slug: 'go', reason: 'phishing' })
    )
    expect(
      queryClient.getQueryState(queryKeys.liveTakedowns)?.isInvalidated
    ).toBe(true)
    expect(queryClient.getQueryState(links)?.isInvalidated).toBe(true)
    const lift = renderHook(() => useLiftTakedown(), { wrapper })
    await act(() => lift.result.current.mutateAsync(2))
    const restore = renderHook(() => useRestoreTakedown(), { wrapper })
    await act(() => restore.result.current.mutateAsync(2))
    expect(calls(fetch)).toEqual([
      ['POST', '/api/v1/admin/takedowns'],
      ['DELETE', '/api/v1/admin/takedowns/2'],
      ['POST', '/api/v1/admin/takedowns/2/restore'],
    ])
  })
})
