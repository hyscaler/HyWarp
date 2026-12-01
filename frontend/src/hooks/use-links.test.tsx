import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  noContent,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { queryKeys } from '@/lib/query-keys'
import {
  useCreateLink,
  useDeletedLinks,
  useDeleteLink,
  useImportLinks,
  useLink,
  useLinkHistory,
  useLinkAnalytics,
  useLinkClicks,
  useLinks,
  useRestoreLink,
  useUpdateLink,
  useWorkspaces,
  useWorkspaceSummary,
} from './use-links'

const link = {
  id: 7,
  workspace_id: 4,
  slug: 'go',
  short_url: 'https://hyw.example/go',
  target_url: 'https://example.com',
  title: '',
  created_at: 1,
  updated_at: 1,
  created_by: 1,
  updated_by: 1,
  deleted_at: null,
  deleted_by: null,
  expires_at: null,
  disabled: false,
  mobile_only: false,
  status: 'active' as const,
  clicks: 3,
  tags: [],
}
const page = { items: [link], total: 1, page: 1, per_page: 20 }

describe('link hooks', () => {
  it('read workspaces, links, deleted links, history and statistics', async () => {
    const fetch = mockFetch(
      jsonResponse({ items: [] }),
      jsonResponse(page),
      jsonResponse(page),
      jsonResponse({ items: [] }),
      jsonResponse({ total: 3 })
    )
    const wrapper = wrapperFor(makeQueryClient())
    const workspaces = renderHook(() => useWorkspaces(), { wrapper })
    await waitFor(() => expect(workspaces.result.current.isSuccess).toBe(true))
    const links = renderHook(() => useLinks(4, 'go', 'Promo', 1, 20), {
      wrapper,
    })
    await waitFor(() => expect(links.result.current.data?.total).toBe(1))
    const deleted = renderHook(() => useDeletedLinks(4, 1, 10, true), {
      wrapper,
    })
    await waitFor(() => expect(deleted.result.current.data?.total).toBe(1))
    const history = renderHook(() => useLinkHistory(7), { wrapper })
    await waitFor(() => expect(history.result.current.isSuccess).toBe(true))
    const range = { from: '2023-10-16', to: '2023-11-14' }
    const stats = renderHook(() => useLinkAnalytics(7, range), { wrapper })
    await waitFor(() => expect(stats.result.current.data?.total).toBe(3))
    expect(fetch.mock.calls.map((_, i) => callOf(fetch, i).url)).toEqual([
      '/api/v1/workspaces',
      '/api/v1/workspaces/4/links?page=1&per_page=20&q=go&tag=Promo',
      '/api/v1/workspaces/4/links/deleted?page=1&per_page=10',
      '/api/v1/links/7/history',
      '/api/v1/links/7/analytics?from=2023-10-16&to=2023-11-14',
    ])
  })

  it('read a workspace summary once there is a workspace', async () => {
    const fetch = mockFetch(jsonResponse({ links: 2 }))
    const wrapper = wrapperFor(makeQueryClient())
    const none = renderHook(() => useWorkspaceSummary(undefined, 30), {
      wrapper,
    })
    expect(none.result.current.fetchStatus).toBe('idle')
    const summary = renderHook(() => useWorkspaceSummary(4, 7), { wrapper })
    await waitFor(() => expect(summary.result.current.isSuccess).toBe(true))
    expect(summary.result.current.data).toEqual({ links: 2 })
    expect(callOf(fetch).url).toBe('/api/v1/workspaces/4/summary?days=7')
  })

  it('wait for a workspace, and for permission to see deleted links', () => {
    const fetch = mockFetch()
    const wrapper = wrapperFor(makeQueryClient())
    const links = renderHook(() => useLinks(undefined, '', '', 1, 20), {
      wrapper,
    })
    const deleted = renderHook(() => useDeletedLinks(4, 1, 10, false), {
      wrapper,
    })
    expect(links.result.current.fetchStatus).toBe('idle')
    expect(deleted.result.current.fetchStatus).toBe('idle')
    expect(fetch).not.toHaveBeenCalled()
  })

  it('read the clicks of a range a page at a time', async () => {
    const range = { from: '2023-10-16', to: '2023-11-14' }
    const fetch = mockFetch(
      jsonResponse({ items: [{ id: 9 }, { id: 8 }], next: 8 }),
      jsonResponse({ items: [{ id: 7 }], next: null })
    )
    const wrapper = wrapperFor(makeQueryClient())
    const clicks = renderHook(() => useLinkClicks(7, range, true), { wrapper })
    await waitFor(() => expect(clicks.result.current.isSuccess).toBe(true))
    expect(clicks.result.current.hasNextPage).toBe(true)
    await act(() => clicks.result.current.fetchNextPage())
    await waitFor(() => expect(clicks.result.current.hasNextPage).toBe(false))
    const ids = clicks.result.current.data?.pages.flatMap((page) =>
      page.items.map((item) => item.id)
    )
    expect(ids).toEqual([9, 8, 7])
    expect(fetch.mock.calls.map((_, i) => callOf(fetch, i).url)).toEqual([
      '/api/v1/links/7/clicks?from=2023-10-16&to=2023-11-14',
      '/api/v1/links/7/clicks?from=2023-10-16&to=2023-11-14&before=8',
    ])
  })

  it('wait for a range, and for detailed analytics', () => {
    const fetch = mockFetch()
    const wrapper = wrapperFor(makeQueryClient())
    const range = { from: '2023-10-16', to: '2023-11-14' }
    const analytics = renderHook(() => useLinkAnalytics(7, null), { wrapper })
    const clicks = renderHook(() => useLinkClicks(7, range, false), { wrapper })
    expect(analytics.result.current.fetchStatus).toBe('idle')
    expect(clicks.result.current.fetchStatus).toBe('idle')
    expect(fetch).not.toHaveBeenCalled()
  })

  it('write links and refresh every list', async () => {
    const queryClient = makeQueryClient()
    const key = queryKeys.linksPage(4, '', '', 1, 20)
    queryClient.setQueryData(key, page)
    const tagsKey = queryKeys.workspaceTags(4)
    queryClient.setQueryData(tagsKey, { items: [] })
    const fetch = mockFetch(
      jsonResponse(link, 201),
      jsonResponse(link),
      noContent(),
      jsonResponse(link),
      jsonResponse({ created: 1 }, 201)
    )
    const wrapper = wrapperFor(queryClient)
    const create = renderHook(() => useCreateLink(4), { wrapper })
    await act(() =>
      create.result.current.mutateAsync({ target_url: 'https://e.com' })
    )
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true)
    // Tags named on a link may be new.
    expect(queryClient.getQueryState(tagsKey)?.isInvalidated).toBe(true)
    const update = renderHook(() => useUpdateLink(), { wrapper })
    await act(() =>
      update.result.current.mutateAsync({ id: 7, input: { title: 'x' } })
    )
    const remove = renderHook(() => useDeleteLink(), { wrapper })
    await act(() => remove.result.current.mutateAsync(7))
    const restore = renderHook(() => useRestoreLink(), { wrapper })
    await act(() => restore.result.current.mutateAsync(7))
    queryClient.setQueryData(key, page)
    const imported = renderHook(() => useImportLinks(4), { wrapper })
    await act(() =>
      imported.result.current.mutateAsync(new Blob(['target_url\n']))
    )
    expect(queryClient.getQueryState(key)?.isInvalidated).toBe(true)
    expect(
      fetch.mock.calls.map((_, i) => [
        callOf(fetch, i).init.method,
        callOf(fetch, i).url,
      ])
    ).toEqual([
      ['POST', '/api/v1/workspaces/4/links'],
      ['PATCH', '/api/v1/links/7'],
      ['DELETE', '/api/v1/links/7'],
      ['POST', '/api/v1/links/7/restore'],
      ['POST', '/api/v1/workspaces/4/links.csv'],
    ])
  })
})

describe('useLink', () => {
  it('reads one link by its ID', async () => {
    const fetch = mockFetch(jsonResponse(link))
    const wrapper = wrapperFor(makeQueryClient())
    const one = renderHook(() => useLink(7), { wrapper })
    await waitFor(() => expect(one.result.current.data?.slug).toBe('go'))
    expect(callOf(fetch).url).toBe('/api/v1/links/7')
  })
})
