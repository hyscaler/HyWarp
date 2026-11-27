import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { tokensApi } from '@/api/tokens'
import { queryKeys } from '@/lib/query-keys'

export function useMyTokens() {
  return useQuery({
    queryKey: queryKeys.myTokens,
    queryFn: ({ signal }) => tokensApi.mine(signal),
  })
}

export function useAllTokens() {
  return useQuery({
    queryKey: queryKeys.allTokens,
    queryFn: ({ signal }) => tokensApi.all(signal),
  })
}

export function useCreateToken() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (input: { name: string; expiresInDays: number | null }) =>
      tokensApi.create(input.name, input.expiresInDays),
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: queryKeys.tokens }),
  })
}

/** Revokes one of the user's own tokens, or, for an admin, anyone's. */
export function useRevokeToken(scope: 'mine' | 'any') {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (id: number) =>
      scope === 'mine' ? tokensApi.revokeMine(id) : tokensApi.revokeAny(id),
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: queryKeys.tokens }),
  })
}
