import { useAuthStore } from '@/stores/auth-store'
import { ApiError, parseProblem } from './errors'

export const API_BASE = '/api/v1'

type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE'

const UNSAFE_METHODS: ReadonlySet<Method> = new Set([
  'POST',
  'PUT',
  'PATCH',
  'DELETE',
])

export interface RequestOptions {
  body?: unknown
  /** A body sent as it is, such as a file, instead of JSON. */
  raw?: { body: Blob | string; contentType: string }
  signal?: AbortSignal
}

function parseRetryAfter(value: string | null): number | undefined {
  if (value === null) return undefined
  const seconds = Number.parseInt(value, 10)
  return Number.isFinite(seconds) && seconds >= 0 ? seconds : undefined
}

function isJson(response: Response): boolean {
  const type = response.headers.get('content-type') ?? ''
  return type.includes('application/json') || type.includes('+json')
}

async function readJson(response: Response): Promise<unknown> {
  try {
    return await response.json()
  } catch {
    return undefined
  }
}

/**
 * Sends one request to the API on the same origin. JSON in and out, the
 * session cookie rides along, and unsafe methods carry the CSRF token held in
 * memory. Failures throw `ApiError`; a network failure has status 0.
 */
export async function request<T>(
  method: Method,
  path: string,
  options: RequestOptions = {}
): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json' }
  let body: Blob | string | undefined
  if (options.raw) {
    headers['Content-Type'] = options.raw.contentType
    body = options.raw.body
  } else if (options.body !== undefined) {
    headers['Content-Type'] = 'application/json'
    body = JSON.stringify(options.body)
  }
  if (UNSAFE_METHODS.has(method)) {
    const token = useAuthStore.getState().csrfToken
    if (token) headers['X-CSRF-Token'] = token
  }

  let response: Response
  try {
    response = await fetch(`${API_BASE}${path}`, {
      method,
      headers,
      credentials: 'same-origin',
      body,
      signal: options.signal,
    })
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') {
      throw error
    }
    throw new ApiError(0, {
      title: 'Network error',
      detail:
        'The server could not be reached. Check your connection and try again.',
    })
  }

  if (!response.ok) {
    const problem = isJson(response)
      ? parseProblem(await readJson(response))
      : {}
    throw new ApiError(
      response.status,
      { title: response.statusText || undefined, ...problem },
      parseRetryAfter(response.headers.get('retry-after'))
    )
  }

  if (response.status === 204 || !isJson(response)) {
    return undefined as T
  }
  return (await response.json()) as T
}

export const api = {
  get: <T>(path: string, signal?: AbortSignal) =>
    request<T>('GET', path, { signal }),
  post: <T>(path: string, body?: unknown) => request<T>('POST', path, { body }),
  put: <T>(path: string, body?: unknown) => request<T>('PUT', path, { body }),
  patch: <T>(path: string, body?: unknown) =>
    request<T>('PATCH', path, { body }),
  delete: <T>(path: string) => request<T>('DELETE', path),
}
