import { api } from './client'

/** What every page may show of the installation, before sign-in too. */
export type Site = {
  /** Where the dashboard and the API live (`PUBLIC_URL`); `null` in setup mode. */
  public_url: string | null
  /** Where short links live (`SHORT_URL`, else `public_url`); `null` in setup mode. */
  short_url: string | null
  /** Where the privacy policy is (`PRIVACY_URL`): a path here or a URL. */
  privacy_url: string | null
}

export const siteApi = {
  get: (signal?: AbortSignal) => api.get<Site>('/site', signal),
}
