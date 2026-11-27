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
import { act, renderHook } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { Session } from '@/api/types'
import { queryKeys } from '@/lib/query-keys'
import {
  useChangePassword,
  useTotpDisable,
  useTotpEnable,
  useTotpSetup,
  useUpdateProfile,
} from './use-me'

describe('signed-in user hooks', () => {
  it('keeps the cached session user in step with the server', async () => {
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.session, makeSession())
    const fetch = mockFetch(
      jsonResponse(makeUser({ name: 'Renamed' })),
      noContent(),
      jsonResponse({ secret: 'ABC', otpauth_url: 'otpauth://totp/x' }),
      jsonResponse(makeUser({ name: 'Renamed', totp_enabled: true })),
      jsonResponse(makeUser({ name: 'Renamed', totp_enabled: false }))
    )
    const { result } = renderHook(
      () => ({
        profile: useUpdateProfile(),
        password: useChangePassword(),
        setup: useTotpSetup(),
        enable: useTotpEnable(),
        disable: useTotpDisable(),
      }),
      { wrapper: wrapperFor(queryClient) }
    )
    const user = () =>
      queryClient.getQueryData<Session>(queryKeys.session)?.user

    await act(() => result.current.profile.mutateAsync('Renamed'))
    expect(user()?.name).toBe('Renamed')

    await act(() =>
      result.current.password.mutateAsync({
        current_password: 'old',
        new_password: 'new-password-123',
      })
    )
    expect(callOf(fetch, 1).body).toEqual({
      current_password: 'old',
      new_password: 'new-password-123',
    })

    const totp = await act(() => result.current.setup.mutateAsync())
    expect(totp.otpauth_url).toBe('otpauth://totp/x')

    await act(() => result.current.enable.mutateAsync('123456'))
    expect(user()?.totp_enabled).toBe(true)

    await act(() => result.current.disable.mutateAsync('pw'))
    expect(user()?.totp_enabled).toBe(false)
  })
})
