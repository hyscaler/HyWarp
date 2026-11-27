import { useMutation, useQueryClient } from '@tanstack/react-query'
import { type SignUpInput, type SignUpResult, signUpApi } from '@/api/sign-up'
import { storeSession } from '@/lib/queries'

/**
 * Creates an account and signs it in, unless it must confirm its email
 * first.
 */
export function useSignUp() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (input: SignUpInput) => signUpApi.signUp(input),
    onSuccess: (result: SignUpResult) => {
      if ('verification_required' in result) return
      storeSession(queryClient, result)
    },
    meta: { skipAuthRedirect: true },
  })
}
