import {
  jsonResponse,
  makeQueryClient,
  makeSession,
  mockFetch,
  problemResponse,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { queryKeys } from '@/lib/query-keys'
import {
  useCurrentUser,
  useSession,
  useSessionExpiryRedirect,
} from './use-session'

describe('useSession and useCurrentUser', () => {
  it('reads the session from the cache', () => {
    const queryClient = makeQueryClient()
    const session = makeSession()
    queryClient.setQueryData(queryKeys.session, session)
    const wrapper = wrapperFor(queryClient)
    expect(renderHook(useSession, { wrapper }).result.current.data).toEqual(
      session
    )
    expect(renderHook(useCurrentUser, { wrapper }).result.current).toEqual(
      session.user
    )
  })

  it('is null before a session is known', async () => {
    mockFetch(problemResponse(401, { title: 'Unauthorized' }))
    const { result } = renderHook(useCurrentUser, {
      wrapper: wrapperFor(makeQueryClient()),
    })
    expect(result.current).toBeNull()
  })
})

describe('useSessionExpiryRedirect', () => {
  it('calls back when a refetch answers 401', async () => {
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.session, makeSession())
    mockFetch(problemResponse(401, { title: 'Unauthorized' }))
    const onExpired = vi.fn()
    renderHook(() => useSessionExpiryRedirect(onExpired), {
      wrapper: wrapperFor(queryClient),
    })
    expect(onExpired).not.toHaveBeenCalled()
    await act(() => queryClient.refetchQueries({ queryKey: queryKeys.session }))
    await waitFor(() => expect(onExpired).toHaveBeenCalledTimes(1))
  })

  it('ignores other failures', async () => {
    const queryClient = makeQueryClient()
    mockFetch(problemResponse(503, { title: 'Unavailable' }))
    const onExpired = vi.fn()
    const { result } = renderHook(
      () => {
        useSessionExpiryRedirect(onExpired)
        return useSession()
      },
      { wrapper: wrapperFor(queryClient) }
    )
    await waitFor(() => expect(result.current.isError).toBe(true))
    expect(onExpired).not.toHaveBeenCalled()
  })

  it('stays quiet while the session is valid', async () => {
    const queryClient = makeQueryClient()
    mockFetch(jsonResponse(makeSession()))
    const onExpired = vi.fn()
    const { result } = renderHook(
      () => {
        useSessionExpiryRedirect(onExpired)
        return useSession()
      },
      { wrapper: wrapperFor(queryClient) }
    )
    await waitFor(() => expect(result.current.isSuccess).toBe(true))
    expect(onExpired).not.toHaveBeenCalled()
  })
})
