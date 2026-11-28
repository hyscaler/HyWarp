import { api } from './client'
import type { OwnerlessOrganization } from './types'

/** Site admins' repair of organizations left without an owner (ADR 0012). */
export const ownerlessApi = {
  list: (signal?: AbortSignal) =>
    api.get<{ items: OwnerlessOrganization[] }>(
      '/admin/organizations/ownerless',
      signal
    ),
  appoint: (id: number, userId: number) =>
    api.post<void>(`/admin/organizations/${id}/owner`, { user_id: userId }),
}
