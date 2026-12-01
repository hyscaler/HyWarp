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

export type OrganizationTokenRole = 'admin' | 'member' | 'viewer'

/** An API token that acts in one organization, with the permissions of its role. */
export interface OrganizationToken {
  id: number
  workspace_id: number
  name: string
  role: OrganizationTokenRole
  prefix: string
  created_at: number
  created_by: number | null
  last_used_at: number | null
  expires_at: number | null
}

/** A new organization token: the only time `token` is shown. */
export type NewOrganizationToken = OrganizationToken & { token: string }

export interface CreateOrganizationTokenInput {
  name: string
  role: OrganizationTokenRole
  expires_in_days: number | null
}

const orgBase = (id: number) => `/organizations/${id}/tokens`

export const organizationTokensApi = {
  list: (id: number, signal?: AbortSignal) =>
    api.get<{ items: OrganizationToken[] }>(orgBase(id), signal),
  create: (id: number, input: CreateOrganizationTokenInput) =>
    api.post<NewOrganizationToken>(orgBase(id), input),
  revoke: (id: number, tokenId: number) =>
    api.delete<void>(`${orgBase(id)}/${tokenId}`),
}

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
