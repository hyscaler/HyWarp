import { useQuery } from '@tanstack/react-query'
import { siteApi } from '@/api/site'

export function useSite() {
  return useQuery({
    queryKey: ['site'],
    queryFn: ({ signal }) => siteApi.get(signal),
    staleTime: Infinity,
  })
}

/** Where the privacy policy is, once known and when there is one. */
export function usePrivacyUrl(): string | undefined {
  return useSite().data?.privacy_url ?? undefined
}
