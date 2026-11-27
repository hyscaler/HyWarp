import { api } from './client'
import type { Role } from './types'

/** A user's state after one change. */
export interface UserVersion {
  version: number
  change: 'created' | 'updated' | 'deleted' | 'restored'
  changed_at: number
  changed_by: number | null
  email: string
  name: string
  role: Role
  totp_enabled: boolean
  disabled: boolean
}

export const userHistoryApi = {
  list: (id: number, signal?: AbortSignal) =>
    api.get<{ items: UserVersion[] }>(`/users/${id}/history`, signal),
}
