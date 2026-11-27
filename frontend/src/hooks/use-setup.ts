import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { setupApi } from '@/api/setup'
import type {
  SetupAdminInput,
  SetupDatabaseInput,
  SetupServerInput,
  SetupStatus,
} from '@/api/types'
import { useAuthStore } from '@/stores/auth-store'
import { useSetupStore } from '@/stores/setup-store'
import { setupReviewQueryOptions, setupStatusQueryOptions } from '@/lib/queries'
import { queryKeys } from '@/lib/query-keys'

const meta = { skipAuthRedirect: true }

export function useSetupStatus() {
  return useQuery(setupStatusQueryOptions)
}

export function useSetupUnlock() {
  return useMutation({
    mutationFn: (secret: string) => setupApi.unlock(secret),
    onSuccess: ({ csrf_token }) => {
      useAuthStore.getState().setCsrfToken(csrf_token)
      useSetupStore.getState().complete(1)
    },
    meta,
  })
}

export function useSetupServer() {
  return useMutation({
    mutationFn: (input: SetupServerInput) => setupApi.server(input),
    onSuccess: () => useSetupStore.getState().complete(2),
    meta,
  })
}

export function useSetupDatabase() {
  return useMutation({
    mutationFn: (input: SetupDatabaseInput) => setupApi.database(input),
    onSuccess: () => useSetupStore.getState().complete(3),
    meta,
  })
}

export function useSetupAdmin() {
  return useMutation({
    mutationFn: (input: SetupAdminInput) => setupApi.admin(input),
    onSuccess: () => useSetupStore.getState().complete(4),
    meta,
  })
}

export function useSetupReview() {
  return useQuery(setupReviewQueryOptions)
}

/**
 * Installs. On success the server leaves setup mode, so the cached status
 * flips, wizard progress and the setup CSRF token are forgotten.
 */
export function useSetupInstall() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: () => setupApi.install(),
    onSuccess: () => {
      queryClient.setQueryData<SetupStatus>(queryKeys.setupStatus, {
        setup_required: false,
      })
      queryClient.removeQueries({ queryKey: queryKeys.setupReview })
      useSetupStore.getState().reset()
      useAuthStore.getState().reset()
    },
    meta,
  })
}
