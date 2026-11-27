import { api } from './client'
import type { Page, User } from './types'
import { MAX_PER_PAGE } from './users'

export interface DeletedUser {
  user: User
  deleted_at: number
  deleted_by: number | null
}

export const deletedUsersApi = {
  list: (page: number, perPage: number, signal?: AbortSignal) => {
    const params = new URLSearchParams({
      page: String(Math.max(1, Math.trunc(page))),
      per_page: String(
        Math.min(MAX_PER_PAGE, Math.max(1, Math.trunc(perPage)))
      ),
    })
    return api.get<Page<DeletedUser>>(
      `/users/deleted?${params.toString()}`,
      signal
    )
  },
  restore: (id: number) => api.post<User>(`/users/${id}/restore`),
}
