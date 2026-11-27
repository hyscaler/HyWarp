import { api } from './client'

export interface ApiToken {
  id: number
  user_id: number
  user_email: string
  name: string
  prefix: string
  created_at: number
  last_used_at: number | null
  expires_at: number | null
}

/** A new token: the only time `token` is shown. */
export type NewApiToken = ApiToken & { token: string }

export const tokensApi = {
  mine: (signal?: AbortSignal) =>
    api.get<{ items: ApiToken[] }>('/me/tokens', signal),
  create: (name: string, expiresInDays: number | null) =>
    api.post<NewApiToken>('/me/tokens', {
      name,
      expires_in_days: expiresInDays,
    }),
  revokeMine: (id: number) => api.delete<void>(`/me/tokens/${id}`),
  all: (signal?: AbortSignal) =>
    api.get<{ items: ApiToken[] }>('/tokens', signal),
  revokeAny: (id: number) => api.delete<void>(`/tokens/${id}`),
}
