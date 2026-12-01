import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  wrapperFor,
} from '@/test/helpers'
import { renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { usePrivacyUrl, useSite } from './use-site'

describe('the site', () => {
  it('loads where the privacy policy is', async () => {
    const fetch = mockFetch(jsonResponse({ privacy_url: '/privacy' }))
    const { result } = renderHook(() => useSite(), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() =>
      expect(result.current.data).toEqual({ privacy_url: '/privacy' })
    )
    expect(callOf(fetch).url).toBe('/api/v1/site')
  })

  it('answers the privacy policy once it is known', async () => {
    mockFetch(jsonResponse({ privacy_url: 'https://example.com/privacy' }))
    const { result } = renderHook(() => usePrivacyUrl(), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    expect(result.current).toBeUndefined()
    await waitFor(() =>
      expect(result.current).toBe('https://example.com/privacy')
    )
  })

  it('answers nothing without a privacy policy', async () => {
    const fetch = mockFetch(jsonResponse({ privacy_url: null }))
    const { result } = renderHook(
      () => ({ site: useSite(), url: usePrivacyUrl() }),
      { wrapper: wrapperFor(makeQueryClient()) }
    )
    await waitFor(() => expect(result.current.site.isSuccess).toBe(true))
    expect(result.current.url).toBeUndefined()
    expect(fetch).toHaveBeenCalledTimes(1)
  })
})
