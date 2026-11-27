import { useMutation, useQueryClient } from '@tanstack/react-query'
import { meApi } from '@/api/me'
import type { User } from '@/api/types'
import { storeCurrentUser } from '@/lib/queries'

function useStoreUser() {
  const queryClient = useQueryClient()
  return (user: User) => storeCurrentUser(queryClient, user)
}

export function useUpdateProfile() {
  const storeUser = useStoreUser()
  return useMutation({
    mutationFn: (name: string) => meApi.updateProfile(name),
    onSuccess: storeUser,
  })
}

export function useChangePassword() {
  return useMutation({
    mutationFn: (input: { current_password: string; new_password: string }) =>
      meApi.changePassword(input.current_password, input.new_password),
  })
}

export function useTotpSetup() {
  return useMutation({ mutationFn: () => meApi.totpSetup() })
}

export function useTotpEnable() {
  const storeUser = useStoreUser()
  return useMutation({
    mutationFn: (code: string) => meApi.totpEnable(code),
    onSuccess: storeUser,
  })
}

export function useTotpDisable() {
  const storeUser = useStoreUser()
  return useMutation({
    mutationFn: (password: string) => meApi.totpDisable(password),
    onSuccess: storeUser,
  })
}
