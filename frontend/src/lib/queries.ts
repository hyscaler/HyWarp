import { type QueryClient, queryOptions } from '@tanstack/react-query'
import { authApi } from '@/api/auth'
import { setupApi } from '@/api/setup'
import type { Session, User } from '@/api/types'
import { usersApi } from '@/api/users'
import { useAuthStore } from '@/stores/auth-store'
import { queryKeys } from './query-keys'

export const setupStatusQueryOptions = queryOptions({
  queryKey: queryKeys.setupStatus,
  queryFn: ({ signal }) => setupApi.status(signal),
  // Changes only through the wizard, which writes the cache itself.
  staleTime: Infinity,
  meta: { skipAuthRedirect: true },
})

export const sessionQueryOptions = queryOptions({
  queryKey: queryKeys.session,
  queryFn: async ({ signal }) => {
    const session = await authApi.session(signal)
    useAuthStore.getState().setSession(session)
    return session
  },
  staleTime: 60 * 1000,
  // The route guard and useSessionExpiryRedirect handle 401 here.
  meta: { skipAuthRedirect: true },
})

export const setupReviewQueryOptions = queryOptions({
  queryKey: queryKeys.setupReview,
  queryFn: ({ signal }) => setupApi.review(signal),
  staleTime: 0,
  gcTime: 0,
  meta: { skipAuthRedirect: true },
})

export const usersQueryOptions = (page: number, perPage: number) =>
  queryOptions({
    queryKey: queryKeys.usersPage(page, perPage),
    queryFn: ({ signal }) => usersApi.list(page, perPage, signal),
  })

/** Stores a signed-in session in the query cache and the auth store. */
export function storeSession(queryClient: QueryClient, session: Session) {
  useAuthStore.getState().setSession(session)
  queryClient.setQueryData(queryKeys.session, session)
}

/** Replaces the signed-in user after the server answered a new copy. */
export function storeCurrentUser(queryClient: QueryClient, user: User) {
  const current = queryClient.getQueryData<Session>(queryKeys.session)
  if (!current || current.user.id !== user.id) return
  useAuthStore.getState().setUser(user)
  queryClient.setQueryData<Session>(queryKeys.session, {
    ...current,
    user,
    totp_required: current.totp_required && !user.totp_enabled,
  })
}

/** Forgets everything tied to the previous session. */
export function clearSession(queryClient: QueryClient) {
  useAuthStore.getState().reset()
  queryClient.removeQueries({ queryKey: queryKeys.session })
  queryClient.removeQueries({ queryKey: queryKeys.users })
  queryClient.removeQueries({ queryKey: queryKeys.workspaces })
  queryClient.removeQueries({ queryKey: queryKeys.organizations })
  queryClient.removeQueries({ queryKey: queryKeys.links })
}
