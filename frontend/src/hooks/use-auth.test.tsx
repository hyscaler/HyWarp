import {
  callOf,
  jsonResponse,
  makeQueryClient,
  makeSession,
  mockFetch,
  noContent,
  problemResponse,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { useAuthStore } from '@/stores/auth-store'
import { queryKeys } from '@/lib/query-keys'
import { useLogin, useLoginTotp, useLogout } from './use-auth'

function setup<T>(hook: () => T) {
  const queryClient = makeQueryClient()
  const view = renderHook(hook, { wrapper: wrapperFor(queryClient) })
  return { queryClient, ...view }
}

const credentials = { email: 'a@example.com', password: 'pw' }

describe('useLogin', () => {
  it('stores the session when no second factor is needed', async () => {
    const session = makeSession()
    mockFetch(jsonResponse(session))
    const { result, queryClient } = setup(useLogin)
    await act(() => result.current.mutateAsync(credentials))
    expect(queryClient.getQueryData(queryKeys.session)).toEqual(session)
    expect(useAuthStore.getState().csrfToken).toBe('csrf-1')
  })

  it('stores nothing while a TOTP code is pending', async () => {
    mockFetch(jsonResponse({ mfa_required: true }))
    const { result, queryClient } = setup(useLogin)
    const answer = await act(() => result.current.mutateAsync(credentials))
    expect(answer).toEqual({ mfa_required: true })
    expect(queryClient.getQueryData(queryKeys.session)).toBeUndefined()
    expect(useAuthStore.getState().csrfToken).toBeNull()
  })

  it('surfaces wrong credentials without redirecting', async () => {
    mockFetch(problemResponse(401, { detail: 'Wrong email or password.' }))
    const { result } = setup(useLogin)
    act(() => result.current.mutate(credentials))
    await waitFor(() => expect(result.current.isError).toBe(true))
    expect(result.current.error).toMatchObject({ status: 401 })
  })
})

describe('useLoginTotp', () => {
  it('stores the session after the code', async () => {
    const session = makeSession()
    const fetch = mockFetch(jsonResponse(session))
    const { result, queryClient } = setup(useLoginTotp)
    await act(() => result.current.mutateAsync('123456'))
    expect(callOf(fetch).body).toEqual({ code: '123456' })
    expect(queryClient.getQueryData(queryKeys.session)).toEqual(session)
  })
})

describe('useLogout', () => {
  it('ends the session on the server and forgets it locally', async () => {
    const fetch = mockFetch(noContent())
    const { result, queryClient } = setup(useLogout)
    queryClient.setQueryData(queryKeys.session, makeSession())
    useAuthStore.getState().setSession(makeSession())
    await act(() => result.current.mutateAsync())
    expect(callOf(fetch).headers['X-CSRF-Token']).toBe('csrf-1')
    expect(queryClient.getQueryData(queryKeys.session)).toBeUndefined()
    expect(useAuthStore.getState().user).toBeNull()
  })

  it('forgets the session even when the server call fails', async () => {
    mockFetch(problemResponse(401, { title: 'Unauthorized' }))
    const { result, queryClient } = setup(useLogout)
    queryClient.setQueryData(queryKeys.session, makeSession())
    await act(() => result.current.mutateAsync().catch(() => {}))
    expect(queryClient.getQueryData(queryKeys.session)).toBeUndefined()
  })
})
