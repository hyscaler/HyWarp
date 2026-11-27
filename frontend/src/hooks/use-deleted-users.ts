import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { deletedUsersApi } from '@/api/deleted-users'
import { queryKeys } from '@/lib/query-keys'

export function useDeletedUsers(page: number, perPage: number) {
  return useQuery({
    queryKey: queryKeys.deletedUsers(page, perPage),
    queryFn: ({ signal }) => deletedUsersApi.list(page, perPage, signal),
    placeholderData: keepPreviousData,
  })
}

/** Restores a deleted user; both lists change. */
export function useRestoreUser() {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn: (id: number) => deletedUsersApi.restore(id),
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: queryKeys.users }),
  })
}
