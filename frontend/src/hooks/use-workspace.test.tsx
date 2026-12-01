import {
  jsonResponse,
  makeQueryClient,
  makeSession,
  mockFetch,
  problemResponse,
  wrapperFor,
} from '@/test/helpers'
import { act, cleanup, renderHook, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it } from 'vitest'
import type { Workspace } from '@/api/types'
import { useWorkspaceStore } from '@/stores/workspace-store'
import { queryKeys } from '@/lib/query-keys'
import { useLinkedWorkspace, useWorkspace } from './use-workspace'

const workspace = (overrides: Partial<Workspace>): Workspace => ({
  id: 1,
  kind: 'personal',
  name: 'Personal',
  slug: null,
  role: 'owner',
  created_at: 1,
  description: '',
  logo: null,
  link_defaults: null,
  ...overrides,
})
const personal = workspace({})
const acme = workspace({ id: 5, kind: 'organization', name: 'Acme' })

/** A signed-in user (ID 1) whose workspaces are already loaded. */
function signedIn(items: Workspace[] = [personal, acme]) {
  const queryClient = makeQueryClient()
  queryClient.setQueryData(queryKeys.session, makeSession())
  queryClient.setQueryData(queryKeys.workspaces, { items })
  return wrapperFor(queryClient)
}

afterEach(() => {
  // Hooks still mounted would choose again when the store is emptied.
  cleanup()
  localStorage.clear()
  useWorkspaceStore.getState().reload()
})

describe('useWorkspace', () => {
  it('starts in the personal workspace and switches for the whole page', () => {
    const wrapper = signedIn()
    const first = renderHook(() => useWorkspace(), { wrapper })
    const second = renderHook(() => useWorkspace(), { wrapper })
    expect(first.result.current.workspaces).toEqual([personal, acme])
    expect(first.result.current.current).toEqual(personal)
    expect(first.result.current.isPending).toBe(false)
    expect(first.result.current.isError).toBe(false)

    act(() => first.result.current.select(5))
    expect(first.result.current.current).toEqual(acme)
    expect(second.result.current.current).toEqual(acme)
  })

  it('remembers the choice of each user across reloads', () => {
    useWorkspaceStore.getState().choose(1, 5)
    useWorkspaceStore.getState().choose(2, 1)
    useWorkspaceStore.getState().reload()
    const { result } = renderHook(() => useWorkspace(), {
      wrapper: signedIn(),
    })
    expect(result.current.current).toEqual(acme)
  })

  it('falls back to Personal when the chosen workspace is gone', () => {
    useWorkspaceStore.getState().choose(1, 5)
    const { result } = renderHook(() => useWorkspace(), {
      wrapper: signedIn([personal]),
    })
    expect(result.current.current).toEqual(personal)
  })

  it('has nothing to show or choose before sign-in', async () => {
    mockFetch(problemResponse(401, { detail: 'Sign in to continue.' }))
    const { result } = renderHook(() => useWorkspace(), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() => expect(result.current.isError).toBe(true))
    expect(result.current.current).toBeNull()
    act(() => result.current.select(5))
    expect(useWorkspaceStore.getState().choices).toEqual({})
  })

  it('loads the workspaces when they are not here yet', async () => {
    mockFetch(jsonResponse({ items: [personal, acme] }))
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.session, makeSession())
    const { result } = renderHook(() => useWorkspace(), {
      wrapper: wrapperFor(queryClient),
    })
    expect(result.current.isPending).toBe(true)
    expect(result.current.current).toBeNull()
    await waitFor(() => expect(result.current.current).toEqual(personal))
  })
})

describe('useLinkedWorkspace', () => {
  it('does nothing for a link that names no workspace', () => {
    const { result } = renderHook(() => useLinkedWorkspace(undefined), {
      wrapper: signedIn(),
    })
    expect(result.current).toBe('none')
    expect(useWorkspaceStore.getState().choices).toEqual({})
  })

  it('chooses the workspace a link names', async () => {
    const { result } = renderHook(() => useLinkedWorkspace(5), {
      wrapper: signedIn(),
    })
    await waitFor(() => expect(result.current).toBe('selected'))
    expect(useWorkspaceStore.getState().choices).toEqual({ '1': 5 })
  })

  it('leaves a workspace that is already current as it is', () => {
    useWorkspaceStore.getState().choose(1, 5)
    const { result } = renderHook(() => useLinkedWorkspace(5), {
      wrapper: signedIn(),
    })
    expect(result.current).toBe('selected')
  })

  it('finds no workspace the user is not a member of, existing or not', () => {
    const { result } = renderHook(() => useLinkedWorkspace(9), {
      wrapper: signedIn(),
    })
    expect(result.current).toBe('missing')
    expect(useWorkspaceStore.getState().choices).toEqual({})
  })

  it('waits for the list, then for the choice', async () => {
    mockFetch(jsonResponse({ items: [personal, acme] }))
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.session, makeSession())
    const { result } = renderHook(() => useLinkedWorkspace(5), {
      wrapper: wrapperFor(queryClient),
    })
    expect(result.current).toBe('loading')
    await waitFor(() => expect(result.current).toBe('selected'))
  })

  it('stays out of the way when the list cannot be read', async () => {
    mockFetch(problemResponse(500, { detail: 'Something went wrong.' }))
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.session, makeSession())
    const { result } = renderHook(() => useLinkedWorkspace(5), {
      wrapper: wrapperFor(queryClient),
    })
    await waitFor(() => expect(result.current).toBe('none'))
  })
})
