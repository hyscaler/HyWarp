import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ownerlessApi } from '@/api/ownerless-organizations'
import { queryKeys } from '@/lib/query-keys'

/** Organizations left without an owner, for site admins to repair. */
export function useOwnerlessOrganizations() {
  return useQuery({
    queryKey: queryKeys.ownerlessOrganizations,
    queryFn: ({ signal }) => ownerlessApi.list(signal),
  })
}

/** Makes a member the owner of an ownerless organization. */
export function useAppointOwner() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: ({ id, userId }: { id: number; userId: number }) =>
      ownerlessApi.appoint(id, userId),
    onSuccess: () =>
      queryClient.invalidateQueries({
        queryKey: queryKeys.ownerlessOrganizations,
      }),
  })
}
