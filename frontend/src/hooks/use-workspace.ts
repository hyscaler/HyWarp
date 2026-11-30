import { useCallback, useEffect } from 'react'
import { useWorkspaceStore } from '@/stores/workspace-store'
import { pickWorkspace } from '@/lib/workspaces'
import { useWorkspaces } from './use-links'
import { useCurrentUser } from './use-session'

/**
 * The workspace the whole dashboard shows: the one chosen in the sidebar,
 * or the personal one. Every page reads it from here.
 */
export function useWorkspace() {
  const user = useCurrentUser()
  const userId = user?.id
  const query = useWorkspaces()
  const chosen = useWorkspaceStore((state) =>
    userId === undefined ? undefined : state.choices[String(userId)]
  )
  const choose = useWorkspaceStore((state) => state.choose)
  const workspaces = query.data?.items ?? []
  const select = useCallback(
    (workspaceId: number) => {
      if (userId !== undefined) choose(userId, workspaceId)
    },
    [userId, choose]
  )
  return {
    workspaces,
    current: pickWorkspace(workspaces, chosen),
    select,
    isPending: query.isPending,
    isError: query.isError,
  }
}

/**
 * Where a link that names a workspace stands: `none` without a workspace in
 * the link (or while the list cannot be read), `loading` until the list is
 * here and the workspace chosen, `selected` once it is the current one, and
 * `missing` when the user belongs to no such workspace. A workspace that
 * does not exist and one the user is not a member of are the same `missing`,
 * as they are the same `404` on the server.
 */
export type LinkedWorkspace = 'none' | 'loading' | 'selected' | 'missing'

/** Chooses the workspace a link names, when the user belongs to it. */
export function useLinkedWorkspace(id: number | undefined): LinkedWorkspace {
  const { workspaces, current, select, isPending, isError } = useWorkspace()
  const member = id !== undefined && workspaces.some((w) => w.id === id)
  const selected = member && current?.id === id
  useEffect(() => {
    if (member && !selected) select(id)
  }, [member, selected, select, id])
  if (id === undefined || isError) return 'none'
  if (isPending) return 'loading'
  if (!member) return 'missing'
  return selected ? 'selected' : 'loading'
}
