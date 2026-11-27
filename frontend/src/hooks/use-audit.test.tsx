import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  wrapperFor,
} from '@/test/helpers'
import { renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { useAudit } from './use-audit'

describe('useAudit', () => {
  it('loads events a page at a time', async () => {
    const page = {
      items: [
        {
          id: 1,
          created_at: 5,
          created_by: 1,
          created_by_email: 'a@example.com',
          action: 'login',
          target: null,
          ip: '10.0.0.1',
        },
      ],
      total: 1,
      page: 2,
      per_page: 0,
    }
    const fetch = mockFetch(jsonResponse(page))
    const { result } = renderHook(() => useAudit(2.7, 0), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() => expect(result.current.data).toEqual(page))
    expect(callOf(fetch).url).toBe('/api/v1/audit?page=2&per_page=1')
  })
})
