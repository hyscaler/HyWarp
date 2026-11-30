import { useMutation } from '@tanstack/react-query'
import { type ForgotInput, emailApi } from '@/api/email'

const quiet = { skipAuthRedirect: true }

export function useForgotPassword() {
  return useMutation({
    mutationFn: (input: ForgotInput) => emailApi.forgot(input),
    meta: quiet,
  })
}

export function useResetPassword() {
  return useMutation({
    mutationFn: (input: { token: string; password: string }) =>
      emailApi.reset(input.token, input.password),
    meta: quiet,
  })
}

export function useVerifyEmail() {
  return useMutation({
    mutationFn: (token: string) => emailApi.verify(token),
    meta: quiet,
  })
}
