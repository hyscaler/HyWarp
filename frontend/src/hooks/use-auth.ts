import { useMutation, useQueryClient } from '@tanstack/react-query'
import { authApi, isMfaRequired } from '@/api/auth'
import type { LoginResult, Session } from '@/api/types'
import { clearSession, storeSession } from '@/lib/queries'

export function useLogin() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (input: { email: string; password: string }) =>
      authApi.login(input.email, input.password),
    onSuccess: (result: LoginResult) => {
      if (!isMfaRequired(result)) storeSession(queryClient, result)
    },
    meta: { skipAuthRedirect: true },
  })
}

export function useLoginTotp() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (code: string) => authApi.loginTotp(code),
    onSuccess: (session: Session) => storeSession(queryClient, session),
    meta: { skipAuthRedirect: true },
  })
}

/** Ends the session on the server; local state is cleared either way. */
export function useLogout() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: async () => {
      try {
        await authApi.logout()
      } finally {
        clearSession(queryClient)
      }
    },
    meta: { skipAuthRedirect: true },
  })
}
