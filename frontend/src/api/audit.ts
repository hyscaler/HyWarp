import { api } from './client'
import type { Page } from './types'
import { MAX_PER_PAGE } from './users'

export interface AuditEvent {
  id: number
  created_at: number
  created_by: number | null
  created_by_email: string | null
  /** The organization API token that did it, when it was not a person. */
  token_name: string | null
  action: string
  target: string | null
  ip: string | null
}

export const auditApi = {
  list: (page: number, perPage: number, signal?: AbortSignal) => {
    const params = new URLSearchParams({
      page: String(Math.max(1, Math.trunc(page))),
      per_page: String(
        Math.min(MAX_PER_PAGE, Math.max(1, Math.trunc(perPage)))
      ),
    })
    return api.get<Page<AuditEvent>>(`/audit?${params.toString()}`, signal)
  },
}
