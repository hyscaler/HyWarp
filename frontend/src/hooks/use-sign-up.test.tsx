import {
  callOf,
  jsonResponse,
  makeQueryClient,
  makeSession,
  mockFetch,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { Session } from '@/api/types'
import { queryKeys } from '@/lib/query-keys'
import { useSignUp } from './use-sign-up'

describe('useSignUp', () => {
  it('creates the account and stores its session', async () => {
    const queryClient = makeQueryClient()
    const session = makeSession({ role: 'member' })
    const fetch = mockFetch(jsonResponse(session, 201))
    const { result } = renderHook(() => useSignUp(), {
      wrapper: wrapperFor(queryClient),
    })
    const input = { name: 'Bob', email: 'bob@example.com', password: 'x' }
    await act(() => result.current.mutateAsync(input))
    await waitFor(() => expect(result.current.isSuccess).toBe(true))
    expect(callOf(fetch, 0)).toMatchObject({
      url: '/api/v1/auth/sign-up',
      init: { method: 'POST' },
      body: input,
    })
    expect(queryClient.getQueryData<Session>(queryKeys.session)).toEqual(
      session
    )
  })

  it('leaves the session alone when the email must be confirmed', async () => {
    const queryClient = makeQueryClient()
    mockFetch(jsonResponse({ verification_required: true }, 202))
    const { result } = renderHook(() => useSignUp(), {
      wrapper: wrapperFor(queryClient),
    })
    const input = { name: 'Bob', email: 'bob@example.com', password: 'x' }
    await act(() => result.current.mutateAsync(input))
    expect(queryClient.getQueryData(queryKeys.session)).toBeUndefined()
  })
})
