import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  wrapperFor,
} from '@/test/helpers'
import { renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { useUserHistory } from './use-user-history'

describe('useUserHistory', () => {
  it("loads a user's versions", async () => {
    const versions = {
      items: [
        {
          version: 1,
          change: 'created',
          changed_at: 5,
          changed_by: null,
          email: 'a@example.com',
          name: 'A',
          role: 'member',
          totp_enabled: false,
          disabled: false,
        },
      ],
    }
    const fetch = mockFetch(jsonResponse(versions))
    const { result } = renderHook(() => useUserHistory(7), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() => expect(result.current.data).toEqual(versions))
    expect(callOf(fetch).url).toBe('/api/v1/users/7/history')
  })
})
