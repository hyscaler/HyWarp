import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import {
  createMemoryHistory,
  createRootRoute,
  createRouter,
  RouterProvider,
} from '@tanstack/react-router'
import { render } from '@testing-library/react'
import { vi } from 'vitest'
import type { Session, User } from '@/api/types'
import { ThemeProvider } from '@/context/theme-provider'

export function jsonResponse(
  body: unknown,
  status = 200,
  headers: Record<string, string> = {}
): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json', ...headers },
  })
}

export function problemResponse(
  status: number,
  problem: Record<string, unknown>,
  headers: Record<string, string> = {}
): Response {
  return new Response(
    JSON.stringify({ type: 'about:blank', status, ...problem }),
    {
      status,
      headers: { 'content-type': 'application/problem+json', ...headers },
    }
  )
}

export function noContent(): Response {
  return new Response(null, { status: 204 })
}

/** Replaces global fetch; each call answers the next response in order. */
export function mockFetch(...responses: (Response | Error)[]) {
  const fn = vi.fn<typeof fetch>()
  for (const response of responses) {
    if (response instanceof Error) fn.mockRejectedValueOnce(response)
    else fn.mockResolvedValueOnce(response)
  }
  vi.stubGlobal('fetch', fn)
  return fn
}

/** The parsed JSON body and headers of the nth fetch call. */
export function callOf(fn: ReturnType<typeof mockFetch>, n = 0) {
  const [url, init = {}] = fn.mock.calls[n]
  const headers = (init.headers ?? {}) as Record<string, string>
  const body =
    typeof init.body === 'string'
      ? (JSON.parse(init.body) as unknown)
      : undefined
  return { url: String(url), init, headers, body }
}

export function makeUser(overrides: Partial<User> = {}): User {
  return {
    id: 1,
    email: 'admin@example.com',
    name: 'Ada Admin',
    role: 'admin',
    totp_enabled: false,
    disabled: false,
    created_at: 1_700_000_000,
    updated_at: 1_700_000_000,
    created_by: null,
    updated_by: null,
    last_login_at: null,
    ...overrides,
  }
}

export function makeSession(overrides: Partial<User> = {}): Session {
  return {
    user: makeUser(overrides),
    csrf_token: 'csrf-1',
    totp_required: false,
  }
}

export function makeQueryClient() {
  return new QueryClient({
    defaultOptions: {
      queries: { retry: false, gcTime: Infinity },
      mutations: { retry: false },
    },
  })
}

export function wrapperFor(queryClient: QueryClient) {
  return function Wrapper({ children }: { children: React.ReactNode }) {
    return (
      <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>
    )
  }
}

/**
 * Renders a page that uses router links and the theme switch, at `/`. The
 * router renders after a tick, so look for the page with `findBy`.
 */
export function renderPage(component: () => React.ReactNode) {
  vi.stubGlobal(
    'matchMedia',
    vi.fn(() => ({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }))
  )
  const router = createRouter({
    routeTree: createRootRoute({ component }),
    history: createMemoryHistory({ initialEntries: ['/'] }),
  })
  return render(
    <QueryClientProvider client={makeQueryClient()}>
      <ThemeProvider>
        {/* The app registers its own route tree as the router's type */}
        <RouterProvider router={router as never} />
      </ThemeProvider>
    </QueryClientProvider>
  )
}
