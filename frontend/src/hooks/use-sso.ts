import { useQuery } from '@tanstack/react-query'
import { ssoApi } from '@/api/sso'

export function useSsoStatus() {
  return useQuery({
    queryKey: ['auth', 'sso'],
    queryFn: ({ signal }) => ssoApi.status(signal),
    staleTime: Infinity,
  })
}
