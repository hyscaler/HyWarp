import { api } from './client'
import type { Tag } from './types'

export const tagsApi = {
  list: (workspaceId: number, signal?: AbortSignal) =>
    api.get<{ items: Tag[] }>(`/workspaces/${workspaceId}/tags`, signal),
  deleted: (workspaceId: number, signal?: AbortSignal) =>
    api.get<{ items: Tag[] }>(
      `/workspaces/${workspaceId}/tags/deleted`,
      signal
    ),
  create: (workspaceId: number, name: string) =>
    api.post<Tag>(`/workspaces/${workspaceId}/tags`, { name }),
  rename: (id: number, name: string) => api.patch<Tag>(`/tags/${id}`, { name }),
  remove: (id: number) => api.delete<void>(`/tags/${id}`),
  restore: (id: number) => api.post<Tag>(`/tags/${id}/restore`),
}
