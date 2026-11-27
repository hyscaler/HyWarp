import { useQuery } from '@tanstack/react-query'
import { userHistoryApi } from '@/api/user-history'
import { queryKeys } from '@/lib/query-keys'

export function useUserHistory(id: number) {
  return useQuery({
    queryKey: queryKeys.userHistory(id),
    queryFn: ({ signal }) => userHistoryApi.list(id, signal),
  })
}
