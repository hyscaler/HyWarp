import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  wrapperFor,
} from '@/test/helpers'
import { renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { ssoApi, ssoErrorMessage } from '@/api/sso'
import { useSsoStatus } from './use-sso'

describe('single sign-on', () => {
  it('loads whether it is on', async () => {
    const fetch = mockFetch(jsonResponse({ enabled: true, name: 'Company' }))
    const { result } = renderHook(() => useSsoStatus(), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() =>
      expect(result.current.data).toEqual({ enabled: true, name: 'Company' })
    )
    expect(callOf(fetch).url).toBe('/api/v1/auth/sso')
  })

  it('builds the start link', () => {
    expect(ssoApi.startUrl()).toBe('/api/v1/auth/sso/start')
    expect(ssoApi.startUrl('/users?page=2')).toBe(
      '/api/v1/auth/sso/start?redirect=%2Fusers%3Fpage%3D2'
    )
  })

  it('explains every failure', () => {
    for (const code of [
      'cancelled',
      'expired',
      'no_account',
      'disabled',
      'unverified',
      'failed',
    ]) {
      expect(ssoErrorMessage(code)).toMatch(/\.$/)
    }
    expect(ssoErrorMessage('cancelled')).toContain('cancelled')
  })
})
