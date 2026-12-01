import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  type CreateOrganizationTokenInput,
  organizationTokensApi,
  tokensApi,
} from '@/api/tokens'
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

/** The API tokens of an organization, for admins and owners; nothing is fetched otherwise. */
export function useOrganizationTokens(id: number, enabled: boolean) {
  return useQuery({
    queryKey: queryKeys.organizationTokens(id),
    queryFn: ({ signal }) => organizationTokensApi.list(id, signal),
    enabled,
  })
}

export function useCreateOrganizationToken(id: number) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (input: CreateOrganizationTokenInput) =>
      organizationTokensApi.create(id, input),
    onSuccess: () =>
      queryClient.invalidateQueries({
        queryKey: queryKeys.organizationTokens(id),
      }),
  })
}

export function useRevokeOrganizationToken(id: number) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (tokenId: number) => organizationTokensApi.revoke(id, tokenId),
    onSuccess: () =>
      queryClient.invalidateQueries({
        queryKey: queryKeys.organizationTokens(id),
      }),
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
