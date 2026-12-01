import { API_BASE, api, request } from './client'
import type {
  CreateLinkInput,
  DayRange,
  ImportResult,
  LinkAnalytics,
  LinkClicksPage,
  LinkVersion,
  Page,
  ShortLink,
  UpdateLinkInput,
  Workspace,
  WorkspaceSummary,
} from './types'
import { MAX_PER_PAGE } from './users'

/** The `page` and `per_page` query parameters, within the server's bounds. */
function pageParams(page: number, perPage: number): URLSearchParams {
  return new URLSearchParams({
    page: String(Math.max(1, Math.trunc(page))),
    per_page: String(Math.min(MAX_PER_PAGE, Math.max(1, Math.trunc(perPage)))),
  })
}

/** The `from` and `to` query parameters of a range of days. */
function rangeParams(range: DayRange): URLSearchParams {
  return new URLSearchParams({ from: range.from, to: range.to })
}

/** Largest CSV file the server imports, in bytes. */
export const MAX_IMPORT_BYTES = 1024 * 1024

/** Most links one import creates. */
export const MAX_IMPORT_ROWS = 5000

export const workspacesApi = {
  list: (signal?: AbortSignal) =>
    api.get<{ items: Workspace[] }>('/workspaces', signal),
  /** The dashboard's figures over the last `days` days (1 to 366). */
  summary: (workspaceId: number, days: number, signal?: AbortSignal) =>
    api.get<WorkspaceSummary>(
      `/workspaces/${workspaceId}/summary?days=${Math.min(366, Math.max(1, Math.trunc(days)))}`,
      signal
    ),
}

export const linksApi = {
  list: (
    workspaceId: number,
    query: { q: string; tag: string; page: number; perPage: number },
    signal?: AbortSignal
  ) => {
    const params = pageParams(query.page, query.perPage)
    const q = query.q.trim()
    if (q) params.set('q', q)
    const tag = query.tag.trim()
    if (tag) params.set('tag', tag)
    return api.get<Page<ShortLink>>(
      `/workspaces/${workspaceId}/links?${params.toString()}`,
      signal
    )
  },
  /** A live link, for every member of its workspace. */
  get: (id: number, signal?: AbortSignal) =>
    api.get<ShortLink>(`/links/${id}`, signal),
  create: (workspaceId: number, input: CreateLinkInput) =>
    api.post<ShortLink>(`/workspaces/${workspaceId}/links`, input),
  update: (id: number, input: UpdateLinkInput) =>
    api.patch<ShortLink>(`/links/${id}`, input),
  remove: (id: number) => api.delete<void>(`/links/${id}`),
  deleted: (
    workspaceId: number,
    page: number,
    perPage: number,
    signal?: AbortSignal
  ) =>
    api.get<Page<ShortLink>>(
      `/workspaces/${workspaceId}/links/deleted?${pageParams(page, perPage).toString()}`,
      signal
    ),
  restore: (id: number) => api.post<ShortLink>(`/links/${id}/restore`),
  history: (id: number, signal?: AbortSignal) =>
    api.get<{ items: LinkVersion[] }>(`/links/${id}/history`, signal),
  analytics: (id: number, range: DayRange, signal?: AbortSignal) =>
    api.get<LinkAnalytics>(
      `/links/${id}/analytics?${rangeParams(range).toString()}`,
      signal
    ),
  /** A page of the clicks kept in a range, those with an ID below `before`. */
  clicks: (
    id: number,
    range: DayRange,
    before: number | null,
    signal?: AbortSignal
  ) => {
    const params = rangeParams(range)
    if (before !== null) params.set('before', String(Math.trunc(before)))
    return api.get<LinkClicksPage>(
      `/links/${id}/clicks?${params.toString()}`,
      signal
    )
  },
  /** Where the clicks kept in a range are served as a CSV download. */
  clicksExportUrl: (id: number, range: DayRange) =>
    `${API_BASE}/links/${id}/clicks.csv?${rangeParams(range).toString()}`,
  /**
   * Where a link's QR code (an SVG image) is served. The version, the link's
   * last change, keeps a cached image from outliving an edited slug.
   */
  qrUrl: (id: number, version: number) =>
    `${API_BASE}/links/${id}/qr.svg?v=${Math.trunc(version)}`,
  /** Where a workspace's live links are served as a CSV download. */
  exportUrl: (workspaceId: number) =>
    `${API_BASE}/workspaces/${workspaceId}/links.csv`,
  /** Creates a link for every row of a CSV file, or none. */
  importCsv: (workspaceId: number, file: Blob | string) =>
    request<ImportResult>('POST', `/workspaces/${workspaceId}/links.csv`, {
      raw: { body: file, contentType: 'text/csv' },
    }),
}
