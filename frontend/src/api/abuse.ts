import { api } from './client'

// Abuse controls for site admins (docs/API.md, ADR 0016).

/** A blocked host: it and every subdomain are refused as link targets. */
export interface BlockedHost {
  id: number
  pattern: string
  reason: string
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  deleted_at: number | null
  deleted_by: number | null
}

export interface BlockedHostVersion {
  version: number
  change: 'created' | 'deleted' | 'restored'
  changed_at: number
  changed_by: number | null
  pattern: string
  reason: string
}

/** A link a site admin took down: only its slug, target and workspace name. */
export interface Takedown {
  id: number
  link_id: number
  slug: string
  target_url: string
  workspace_name: string
  reason: string
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  lifted_at: number | null
  lifted_by: number | null
}

export interface TakedownVersion {
  version: number
  change: 'created' | 'lifted' | 'restored'
  changed_at: number
  changed_by: number | null
  link_id: number
  slug: string
  target_url: string
  reason: string
}

export interface BlockHostInput {
  pattern: string
  reason?: string
}

export interface TakeDownInput {
  slug: string
  reason: string
}

type Items<T> = { items: T[] }

export const blockedHostsApi = {
  list: (signal?: AbortSignal) =>
    api.get<Items<BlockedHost>>('/admin/blocked-hosts', signal),
  deleted: (signal?: AbortSignal) =>
    api.get<Items<BlockedHost>>('/admin/blocked-hosts/deleted', signal),
  create: (input: BlockHostInput) =>
    api.post<BlockedHost>('/admin/blocked-hosts', input),
  remove: (id: number) => api.delete<void>(`/admin/blocked-hosts/${id}`),
  restore: (id: number) =>
    api.post<BlockedHost>(`/admin/blocked-hosts/${id}/restore`),
  history: (id: number, signal?: AbortSignal) =>
    api.get<Items<BlockedHostVersion>>(
      `/admin/blocked-hosts/${id}/history`,
      signal
    ),
}

export const takedownsApi = {
  list: (signal?: AbortSignal) =>
    api.get<Items<Takedown>>('/admin/takedowns', signal),
  lifted: (signal?: AbortSignal) =>
    api.get<Items<Takedown>>('/admin/takedowns/lifted', signal),
  create: (input: TakeDownInput) =>
    api.post<Takedown>('/admin/takedowns', input),
  lift: (id: number) => api.delete<void>(`/admin/takedowns/${id}`),
  restore: (id: number) => api.post<Takedown>(`/admin/takedowns/${id}/restore`),
  history: (id: number, signal?: AbortSignal) =>
    api.get<Items<TakedownVersion>>(`/admin/takedowns/${id}/history`, signal),
}
