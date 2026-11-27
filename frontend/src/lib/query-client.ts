import { MutationCache, QueryCache, QueryClient } from '@tanstack/react-query'
import { hasStatus, isApiError } from '@/api/errors'

export interface AppMeta extends Record<string, unknown> {
  /** A 401 here is an expected answer (wrong secret, wrong password, ...). */
  skipAuthRedirect?: boolean
}

declare module '@tanstack/react-query' {
  interface Register {
    queryMeta: AppMeta
    mutationMeta: AppMeta
  }
}

/** Client errors are final; network and server errors get two more tries. */
export function shouldRetry(failureCount: number, error: unknown): boolean {
  if (isApiError(error) && error.status >= 400 && error.status < 500) {
    return false
  }
  return failureCount < 2
}

export function needsSignIn(error: unknown, meta?: AppMeta): boolean {
  return hasStatus(error, 401) && meta?.skipAuthRedirect !== true
}

export interface QueryClientHooks {
  /** Called when a request made while signed in answers 401. */
  onUnauthorized: () => void
}

export function createQueryClient({ onUnauthorized }: QueryClientHooks) {
  return new QueryClient({
    defaultOptions: {
      queries: { retry: shouldRetry, staleTime: 10 * 1000 },
      mutations: { retry: false },
    },
    queryCache: new QueryCache({
      onError: (error, query) => {
        if (needsSignIn(error, query.meta)) onUnauthorized()
      },
    }),
    mutationCache: new MutationCache({
      onError: (error, _variables, _context, mutation) => {
        if (needsSignIn(error, mutation.meta)) onUnauthorized()
      },
    }),
  })
}

export interface LocationLike {
  href: string
  pathname: string
}

/**
 * Builds the handler for an expired session: forget the session, then send
 * the user to the sign-in page with a way back, unless already on a page that
 * needs no session.
 */
export function createUnauthorizedHandler(deps: {
  getLocation: () => LocationLike
  isPublicPath: (pathname: string) => boolean
  clear: () => void
  goToSignIn: (redirect: string) => void
}) {
  return () => {
    deps.clear()
    const location = deps.getLocation()
    if (deps.isPublicPath(location.pathname)) return
    deps.goToSignIn(location.href)
  }
}
