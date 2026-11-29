import {
  callOf,
  jsonResponse,
  mockFetch,
  noContent,
  problemResponse,
} from '@/test/helpers'
import { describe, expect, it, vi } from 'vitest'
import { useAuthStore } from '@/stores/auth-store'
import { API_BASE, api, request } from './client'
import { ApiError } from './errors'

describe('request', () => {
  it('sends GET to the API base on the same origin', async () => {
    const fetch = mockFetch(jsonResponse({ ok: true }))
    await expect(api.get('/thing')).resolves.toEqual({ ok: true })
    const { url, init, headers } = callOf(fetch)
    expect(url).toBe(`${API_BASE}/thing`)
    expect(init.method).toBe('GET')
    expect(init.credentials).toBe('same-origin')
    expect(init.body).toBeUndefined()
    expect(headers).toEqual({ Accept: 'application/json' })
  })

  it('passes the abort signal through', async () => {
    const fetch = mockFetch(jsonResponse({}))
    const controller = new AbortController()
    await api.get('/thing', controller.signal)
    expect(callOf(fetch).init.signal).toBe(controller.signal)
  })

  it('sends JSON bodies and the CSRF token on unsafe methods', async () => {
    useAuthStore.getState().setCsrfToken('tok')
    const fetch = mockFetch(
      jsonResponse({ id: 1 }),
      jsonResponse({ id: 2 }),
      noContent(),
      noContent()
    )
    await api.post('/a', { x: 1 })
    await api.patch('/b', { y: 2 })
    await api.delete('/c')
    await request('PUT', '/d')

    const post = callOf(fetch, 0)
    expect(post.init.method).toBe('POST')
    expect(post.body).toEqual({ x: 1 })
    expect(post.headers['Content-Type']).toBe('application/json')
    expect(post.headers['X-CSRF-Token']).toBe('tok')

    expect(callOf(fetch, 1).init.method).toBe('PATCH')
    expect(callOf(fetch, 1).headers['X-CSRF-Token']).toBe('tok')
    const del = callOf(fetch, 2)
    expect(del.init.method).toBe('DELETE')
    expect(del.headers['X-CSRF-Token']).toBe('tok')
    expect(del.headers['Content-Type']).toBeUndefined()
    expect(callOf(fetch, 3).headers['X-CSRF-Token']).toBe('tok')
  })

  it('never sends the CSRF token on GET', async () => {
    useAuthStore.getState().setCsrfToken('tok')
    const fetch = mockFetch(jsonResponse({}))
    await api.get('/x')
    expect(callOf(fetch).headers['X-CSRF-Token']).toBeUndefined()
  })

  it('omits the CSRF header when no token is known', async () => {
    const fetch = mockFetch(noContent())
    await api.post('/x')
    expect(callOf(fetch).headers['X-CSRF-Token']).toBeUndefined()
  })

  it('answers undefined for 204 and non-JSON bodies', async () => {
    mockFetch(
      noContent(),
      new Response('plain', {
        status: 200,
        headers: { 'content-type': 'text/plain' },
      }),
      new Response(null, { status: 200 })
    )
    await expect(api.post('/x')).resolves.toBeUndefined()
    await expect(api.get('/y')).resolves.toBeUndefined()
    await expect(api.get('/z')).resolves.toBeUndefined()
  })

  it('throws ApiError with the parsed problem', async () => {
    mockFetch(
      problemResponse(422, {
        title: 'Invalid input',
        errors: { port: 'must be between 1 and 65535' },
      })
    )
    const error = await api.post('/setup/server', {}).catch((e: unknown) => e)
    expect(error).toBeInstanceOf(ApiError)
    expect(error).toMatchObject({
      status: 422,
      title: 'Invalid input',
      errors: { port: 'must be between 1 and 65535' },
    })
  })

  it('reads Retry-After on 429', async () => {
    mockFetch(
      problemResponse(
        429,
        { title: 'Too many requests' },
        { 'Retry-After': '30' }
      ),
      problemResponse(
        429,
        { title: 'Too many requests' },
        { 'Retry-After': 'soon' }
      ),
      problemResponse(
        429,
        { title: 'Too many requests' },
        { 'Retry-After': '-1' }
      )
    )
    await expect(api.post('/a')).rejects.toMatchObject({ retryAfter: 30 })
    await expect(api.post('/a')).rejects.toMatchObject({
      retryAfter: undefined,
    })
    await expect(api.post('/a')).rejects.toMatchObject({
      retryAfter: undefined,
    })
  })

  it('uses the status text when the error body is not JSON', async () => {
    mockFetch(
      new Response('<html>bad gateway</html>', {
        status: 502,
        statusText: 'Bad Gateway',
        headers: { 'content-type': 'text/html' },
      }),
      new Response('', { status: 500 })
    )
    await expect(api.get('/x')).rejects.toMatchObject({
      status: 502,
      title: 'Bad Gateway',
    })
    await expect(api.get('/x')).rejects.toMatchObject({
      status: 500,
      title: 'The server failed to answer. Try again in a moment.',
    })
  })

  it('survives a broken JSON error body', async () => {
    mockFetch(
      new Response('{not json', {
        status: 400,
        statusText: 'Bad Request',
        headers: { 'content-type': 'application/problem+json' },
      })
    )
    await expect(api.get('/x')).rejects.toMatchObject({
      status: 400,
      title: 'Bad Request',
    })
  })

  it('turns network failures into status 0', async () => {
    mockFetch(new TypeError('Failed to fetch'))
    await expect(api.get('/x')).rejects.toMatchObject({
      status: 0,
      title: 'Network error',
      detail:
        'The server could not be reached. Check your connection and try again.',
    })
  })

  it('rethrows aborts unchanged', async () => {
    const abort = new DOMException('aborted', 'AbortError')
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(abort))
    await expect(api.get('/x')).rejects.toBe(abort)
  })

  it('treats other DOMExceptions as network failures', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockRejectedValue(new DOMException('nope', 'NetworkError'))
    )
    await expect(api.get('/x')).rejects.toMatchObject({ status: 0 })
  })
})
