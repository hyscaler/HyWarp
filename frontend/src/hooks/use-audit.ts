import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { auditApi } from '@/api/audit'
import { queryKeys } from '@/lib/query-keys'

export function useAudit(page: number, perPage: number) {
  return useQuery({
    queryKey: queryKeys.audit(page, perPage),
    queryFn: ({ signal }) => auditApi.list(page, perPage, signal),
    placeholderData: keepPreviousData,
  })
}
