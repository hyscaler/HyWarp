import {
  skipToken,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { tagsApi } from '@/api/tags'
import { queryKeys } from '@/lib/query-keys'

/** A workspace's live tags, by name; nothing is fetched without a workspace. */
export function useTags(workspaceId: number | undefined) {
  return useQuery({
    queryKey: queryKeys.workspaceTags(workspaceId ?? 0),
    queryFn:
      workspaceId === undefined
        ? skipToken
        : ({ signal }) => tagsApi.list(workspaceId, signal),
  })
}

/** A workspace's deleted tags, for its admins and owners. */
export function useDeletedTags(workspaceId: number, enabled: boolean) {
  return useQuery({
    queryKey: queryKeys.deletedTags(workspaceId),
    queryFn: ({ signal }) => tagsApi.deleted(workspaceId, signal),
    enabled,
  })
}

/** Every tag write changes the tags and the links that carry them. */
function useTagsMutation<TInput, TOutput>(
  mutationFn: (input: TInput) => Promise<TOutput>
) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.tags }),
        queryClient.invalidateQueries({ queryKey: queryKeys.links }),
      ]),
  })
}

export function useCreateTag(workspaceId: number) {
  return useTagsMutation((name: string) => tagsApi.create(workspaceId, name))
}

export function useRenameTag() {
  return useTagsMutation(({ id, name }: { id: number; name: string }) =>
    tagsApi.rename(id, name)
  )
}

export function useDeleteTag() {
  return useTagsMutation((id: number) => tagsApi.remove(id))
}

export function useRestoreTag() {
  return useTagsMutation((id: number) => tagsApi.restore(id))
}
