import { api } from './client'
import type { CreateUserInput, Page, UpdateUserInput, User } from './types'

export const MAX_PER_PAGE = 100

export const usersApi = {
  list: (page: number, perPage: number, signal?: AbortSignal) => {
    const params = new URLSearchParams({
      page: String(Math.max(1, Math.trunc(page))),
      per_page: String(
        Math.min(MAX_PER_PAGE, Math.max(1, Math.trunc(perPage)))
      ),
    })
    return api.get<Page<User>>(`/users?${params.toString()}`, signal)
  },
  create: (input: CreateUserInput) => api.post<User>('/users', input),
  update: (id: number, input: UpdateUserInput) =>
    api.patch<User>(`/users/${id}`, input),
  remove: (id: number) => api.delete<void>(`/users/${id}`),
}
