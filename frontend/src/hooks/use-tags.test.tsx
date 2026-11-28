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
  useCreateTag,
  useDeleteTag,
  useDeletedTags,
  useRenameTag,
  useRestoreTag,
  useTags,
} from './use-tags'

const tag = {
  id: 3,
  workspace_id: 4,
  name: 'Promo',
  links: 2,
  created_at: 1,
  updated_at: 1,
  created_by: 1,
  updated_by: 1,
  deleted_at: null,
  deleted_by: null,
}

describe('tag hooks', () => {
  it('read live and deleted tags', async () => {
    const fetch = mockFetch(
      jsonResponse({ items: [tag] }),
      jsonResponse({ items: [] })
    )
    const wrapper = wrapperFor(makeQueryClient())
    const tags = renderHook(() => useTags(4), { wrapper })
    await waitFor(() => expect(tags.result.current.data?.items).toHaveLength(1))
    const deleted = renderHook(() => useDeletedTags(4, true), { wrapper })
    await waitFor(() => expect(deleted.result.current.isSuccess).toBe(true))
    expect(fetch.mock.calls.map((_, i) => callOf(fetch, i).url)).toEqual([
      '/api/v1/workspaces/4/tags',
      '/api/v1/workspaces/4/tags/deleted',
    ])
  })

  it('wait for a workspace, and for permission to see deleted tags', () => {
    const fetch = mockFetch()
    const wrapper = wrapperFor(makeQueryClient())
    const tags = renderHook(() => useTags(undefined), { wrapper })
    const deleted = renderHook(() => useDeletedTags(4, false), { wrapper })
    expect(tags.result.current.fetchStatus).toBe('idle')
    expect(deleted.result.current.fetchStatus).toBe('idle')
    expect(fetch).not.toHaveBeenCalled()
  })

  it('write tags and refresh the tags and the links', async () => {
    const queryClient = makeQueryClient()
    const tagsKey = queryKeys.workspaceTags(4)
    const linksKey = queryKeys.linksPage(4, '', '', 1, 20)
    const fetch = mockFetch(
      jsonResponse(tag, 201),
      jsonResponse(tag),
      noContent(),
      jsonResponse(tag)
    )
    const wrapper = wrapperFor(queryClient)
    const refreshed = async (run: () => Promise<unknown>) => {
      queryClient.setQueryData(tagsKey, { items: [] })
      queryClient.setQueryData(linksKey, { items: [] })
      await act(run)
      expect(queryClient.getQueryState(tagsKey)?.isInvalidated).toBe(true)
      expect(queryClient.getQueryState(linksKey)?.isInvalidated).toBe(true)
    }
    const create = renderHook(() => useCreateTag(4), { wrapper })
    await refreshed(() => create.result.current.mutateAsync('Promo'))
    const rename = renderHook(() => useRenameTag(), { wrapper })
    await refreshed(() =>
      rename.result.current.mutateAsync({ id: 3, name: 'PROMO' })
    )
    const remove = renderHook(() => useDeleteTag(), { wrapper })
    await refreshed(() => remove.result.current.mutateAsync(3))
    const restore = renderHook(() => useRestoreTag(), { wrapper })
    await refreshed(() => restore.result.current.mutateAsync(3))
    expect(
      fetch.mock.calls.map((_, i) => [
        callOf(fetch, i).init.method,
        callOf(fetch, i).url,
      ])
    ).toEqual([
      ['POST', '/api/v1/workspaces/4/tags'],
      ['PATCH', '/api/v1/tags/3'],
      ['DELETE', '/api/v1/tags/3'],
      ['POST', '/api/v1/tags/3/restore'],
    ])
  })
})
