import {
  callOf,
  jsonResponse,
  makeQueryClient,
  makeSession,
  makeUser,
  mockFetch,
  noContent,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { Session } from '@/api/types'
import { queryKeys } from '@/lib/query-keys'
import {
  useCreateUser,
  useDeleteUser,
  useUpdateUser,
  useUsers,
} from './use-users'

const page = (n: number) => ({
  items: [makeUser({ id: n })],
  total: 40,
  page: n,
  per_page: 20,
})

describe('useUsers', () => {
  it('loads a page and keeps it while the next one loads', async () => {
    mockFetch(jsonResponse(page(1)), jsonResponse(page(2)))
    const queryClient = makeQueryClient()
    const { result, rerender } = renderHook(
      ({ n }: { n: number }) => useUsers(n, 20),
      { wrapper: wrapperFor(queryClient), initialProps: { n: 1 } }
    )
    await waitFor(() => expect(result.current.data?.page).toBe(1))
    rerender({ n: 2 })
    expect(result.current.data?.page).toBe(1)
    expect(result.current.isPlaceholderData).toBe(true)
    await waitFor(() => expect(result.current.data?.page).toBe(2))
  })
})

describe('user mutations', () => {
  it('create, update and delete refresh the list', async () => {
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.session, makeSession())
    queryClient.setQueryData(queryKeys.usersPage(1, 20), page(1))
    const fetch = mockFetch(
      jsonResponse(makeUser({ id: 5 }), 201),
      jsonResponse(makeUser({ id: 5, disabled: true })),
      jsonResponse(makeUser({ id: 1, name: 'Me Renamed' })),
      noContent()
    )
    const { result } = renderHook(
      () => ({
        create: useCreateUser(),
        update: useUpdateUser(),
        remove: useDeleteUser(),
      }),
      { wrapper: wrapperFor(queryClient) }
    )
    const stale = () =>
      queryClient.getQueryState(queryKeys.usersPage(1, 20))?.isInvalidated

    await act(() =>
      result.current.create.mutateAsync({
        email: 'b@example.com',
        name: 'B',
        role: 'member',
        password: 'long-enough-pw',
      })
    )
    expect(stale()).toBe(true)

    queryClient.setQueryData(queryKeys.usersPage(1, 20), page(1))
    await act(() =>
      result.current.update.mutateAsync({ id: 5, input: { disabled: true } })
    )
    expect(callOf(fetch, 1).body).toEqual({ disabled: true })
    expect(stale()).toBe(true)
    expect(
      queryClient.getQueryData<Session>(queryKeys.session)?.user.name
    ).toBe('Ada Admin')

    await act(() =>
      result.current.update.mutateAsync({
        id: 1,
        input: { name: 'Me Renamed' },
      })
    )
    expect(
      queryClient.getQueryData<Session>(queryKeys.session)?.user.name
    ).toBe('Me Renamed')

    queryClient.setQueryData(queryKeys.usersPage(1, 20), page(1))
    await act(() => result.current.remove.mutateAsync(5))
    expect(callOf(fetch, 3).url).toBe('/api/v1/users/5')
    expect(stale()).toBe(true)
  })
})
