import {
  callOf,
  makeQueryClient,
  mockFetch,
  noContent,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import {
  useForgotPassword,
  useResetPassword,
  useVerifyEmail,
} from './use-email'

describe('email hooks', () => {
  it('ask for a reset, reset, and confirm', async () => {
    const fetch = mockFetch(
      new Response(null, { status: 202 }),
      noContent(),
      noContent()
    )
    const wrapper = wrapperFor(makeQueryClient())
    const forgot = renderHook(() => useForgotPassword(), { wrapper })
    await act(() =>
      forgot.result.current.mutateAsync({ email: 'a@example.com' })
    )
    const reset = renderHook(() => useResetPassword(), { wrapper })
    await act(() =>
      reset.result.current.mutateAsync({ token: 't', password: 'p' })
    )
    const verify = renderHook(() => useVerifyEmail(), { wrapper })
    await act(() => verify.result.current.mutateAsync('v'))
    expect(callOf(fetch, 0)).toMatchObject({
      url: '/api/v1/auth/password/forgot',
      body: { email: 'a@example.com' },
    })
    expect(callOf(fetch, 1)).toMatchObject({
      url: '/api/v1/auth/password/reset',
      body: { token: 't', password: 'p' },
    })
    expect(callOf(fetch, 2)).toMatchObject({
      url: '/api/v1/auth/verify',
      body: { token: 'v' },
    })
  })
})
