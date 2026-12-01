import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  wrapperFor,
} from '@/test/helpers'
import { renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { bareHost, usePrivacyUrl, useSite, useSiteHosts } from './use-site'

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

  it('keeps the answer for the whole session', async () => {
    const fetch = mockFetch(jsonResponse({ privacy_url: null }))
    const client = makeQueryClient()
    const first = renderHook(() => useSite(), { wrapper: wrapperFor(client) })
    await waitFor(() => expect(first.result.current.isSuccess).toBe(true))
    first.unmount()
    renderHook(() => useSite(), { wrapper: wrapperFor(client) })
    expect(fetch).toHaveBeenCalledTimes(1)
  })
})

describe('bareHost', () => {
  it('drops the scheme and a trailing slash, keeping a port', () => {
    expect(bareHost('https://go.test')).toBe('go.test')
    expect(bareHost('http://127.0.0.1:8080/')).toBe('127.0.0.1:8080')
    expect(bareHost('go.test')).toBe('go.test')
  })
})

describe('the site hosts', () => {
  const here = window.location.origin
  const hostsOf = () =>
    renderHook(() => useSiteHosts(), { wrapper: wrapperFor(makeQueryClient()) })

  it('are the configured addresses, the short one apart', async () => {
    mockFetch(
      jsonResponse({
        public_url: 'https://links.test',
        short_url: 'https://s.test',
        privacy_url: null,
      })
    )
    const { result } = hostsOf()
    await waitFor(() =>
      expect(result.current.publicUrl).toBe('https://links.test')
    )
    expect(result.current).toEqual({
      publicUrl: 'https://links.test',
      shortUrl: 'https://s.test',
      publicHost: 'links.test',
      shortHost: 's.test',
    })
  })

  it('are the page itself until the answer comes, and when it fails', async () => {
    const fetch = mockFetch(new Error('offline'))
    const { result } = hostsOf()
    expect(result.current.publicUrl).toBe(here)
    expect(result.current.shortUrl).toBe(here)
    await waitFor(() => expect(fetch).toHaveBeenCalled())
    expect(result.current.publicHost).toBe(window.location.host)
  })

  it('are the page itself in setup mode, where nothing is known', async () => {
    const fetch = mockFetch(
      jsonResponse({ public_url: null, short_url: null, privacy_url: null })
    )
    const { result } = hostsOf()
    await waitFor(() => expect(fetch).toHaveBeenCalled())
    await waitFor(() => expect(result.current.shortUrl).toBe(here))
  })

  it('have a short address that follows the public one when it is missing', async () => {
    mockFetch(
      jsonResponse({
        public_url: 'https://links.test',
        short_url: null,
        privacy_url: null,
      })
    )
    const { result } = hostsOf()
    await waitFor(() => expect(result.current.shortHost).toBe('links.test'))
  })
})
