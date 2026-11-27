import {
  callOf,
  jsonResponse,
  makeQueryClient,
  makeUser,
  mockFetch,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { useDeletedUsers, useRestoreUser } from './use-deleted-users'

describe('useDeletedUsers', () => {
  it('loads deleted users a page at a time', async () => {
    const page = {
      items: [{ user: makeUser({ id: 2 }), deleted_at: 5, deleted_by: 1 }],
      total: 1,
      page: 1,
      per_page: 10,
    }
    const fetch = mockFetch(jsonResponse(page))
    const { result } = renderHook(() => useDeletedUsers(0, 500), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() => expect(result.current.data).toEqual(page))
    expect(callOf(fetch).url).toBe('/api/v1/users/deleted?page=1&per_page=100')
  })
})

describe('useRestoreUser', () => {
  it('restores and refreshes the user lists', async () => {
    const queryClient = makeQueryClient()
    queryClient.setQueryData(['users', { page: 1, perPage: 20 }], 'stale')
    const fetch = mockFetch(jsonResponse(makeUser({ id: 2 })))
    const { result } = renderHook(() => useRestoreUser(), {
      wrapper: wrapperFor(queryClient),
    })
    await act(() => result.current.mutateAsync(2))
    expect(callOf(fetch)).toMatchObject({
      url: '/api/v1/users/2/restore',
      init: { method: 'POST' },
    })
    expect(
      queryClient.getQueryState(['users', { page: 1, perPage: 20 }])
        ?.isInvalidated
    ).toBe(true)
  })
})
