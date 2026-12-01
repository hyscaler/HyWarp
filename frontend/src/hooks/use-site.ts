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

/** An address as a bare host, the way a short link is shown. */
export function bareHost(url: string): string {
  return url.replace(/^[a-z][a-z0-9+.-]*:\/\//i, '').replace(/\/+$/, '')
}

/** The installation's own addresses, with and without the scheme. */
export type SiteHosts = {
  /** Origin of the dashboard and the API. */
  publicUrl: string
  /** Origin of the short links. */
  shortUrl: string
  publicHost: string
  shortHost: string
}

/**
 * Where this server is, from the site answer. Until it arrives, when it
 * fails and in setup mode, the address of the page itself, so nothing
 * shows a made-up host and then swaps it.
 */
export function useSiteHosts(): SiteHosts {
  const site = useSite().data
  const here = window.location.origin
  const publicUrl = site?.public_url ?? here
  const shortUrl = site?.short_url ?? publicUrl
  return {
    publicUrl,
    shortUrl,
    publicHost: bareHost(publicUrl),
    shortHost: bareHost(shortUrl),
  }
}
