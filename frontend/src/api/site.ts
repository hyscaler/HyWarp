import { api } from './client'

/** What every page may show of the installation, before sign-in too. */
export type Site = {
  /** Where the privacy policy is (`PRIVACY_URL`): a path here or a URL. */
  privacy_url: string | null
}

export const siteApi = {
  get: (signal?: AbortSignal) => api.get<Site>('/site', signal),
}
