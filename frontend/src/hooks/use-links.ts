import {
  keepPreviousData,
  skipToken,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { linksApi, workspacesApi } from '@/api/links'
import type { CreateLinkInput, DayRange, UpdateLinkInput } from '@/api/types'
import { queryKeys } from '@/lib/query-keys'

/** The signed-in user's workspaces, the personal one first. */
export function useWorkspaces() {
  return useQuery({
    queryKey: queryKeys.workspaces,
    queryFn: ({ signal }) => workspacesApi.list(signal),
  })
}

/** A workspace's dashboard figures over the last `days` days; nothing is fetched without a workspace. */
export function useWorkspaceSummary(
  workspaceId: number | undefined,
  days: number
) {
  return useQuery({
    queryKey: queryKeys.workspaceSummary(workspaceId ?? 0, days),
    queryFn:
      workspaceId === undefined
        ? skipToken
        : ({ signal }) => workspacesApi.summary(workspaceId, days, signal),
    placeholderData: keepPreviousData,
  })
}

/** A page of a workspace's live links, with the tag named `tag` if it is not empty; nothing is fetched without a workspace. */
export function useLinks(
  workspaceId: number | undefined,
  q: string,
  tag: string,
  page: number,
  perPage: number
) {
  return useQuery({
    queryKey: queryKeys.linksPage(workspaceId ?? 0, q, tag, page, perPage),
    queryFn:
      workspaceId === undefined
        ? skipToken
        : ({ signal }) =>
            linksApi.list(workspaceId, { q, tag, page, perPage }, signal),
    placeholderData: keepPreviousData,
  })
}

/** A page of a workspace's deleted links, for its admins and owners. */
export function useDeletedLinks(
  workspaceId: number,
  page: number,
  perPage: number,
  enabled: boolean
) {
  return useQuery({
    queryKey: queryKeys.deletedLinks(workspaceId, page, perPage),
    queryFn: ({ signal }) =>
      linksApi.deleted(workspaceId, page, perPage, signal),
    enabled,
    placeholderData: keepPreviousData,
  })
}

/** One live link, by its ID. */
export function useLink(id: number) {
  return useQuery({
    queryKey: queryKeys.link(id),
    queryFn: ({ signal }) => linksApi.get(id, signal),
  })
}

export function useLinkHistory(id: number) {
  return useQuery({
    queryKey: queryKeys.linkHistory(id),
    queryFn: ({ signal }) => linksApi.history(id, signal),
  })
}

/** A link's analytics over a range of days; nothing is fetched without a range. */
export function useLinkAnalytics(id: number, range: DayRange | null) {
  return useQuery({
    queryKey: queryKeys.linkAnalytics(id, range),
    queryFn:
      range === null
        ? skipToken
        : ({ signal }) => linksApi.analytics(id, range, signal),
    placeholderData: keepPreviousData,
  })
}

/**
 * The clicks kept in a range, newest first, a page at a time. Only fetched
 * when `enabled`: an installation without detailed analytics has none.
 */
export function useLinkClicks(id: number, range: DayRange, enabled: boolean) {
  return useInfiniteQuery({
    queryKey: queryKeys.linkClicks(id, range),
    queryFn: ({ pageParam, signal }) =>
      linksApi.clicks(id, range, pageParam, signal),
    initialPageParam: null as number | null,
    getNextPageParam: (last) => last.next,
    enabled,
  })
}

/** Every write changes some list of links, and may make tags: refresh them. */
function useLinksMutation<TInput, TOutput>(
  mutationFn: (input: TInput) => Promise<TOutput>
) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.links }),
        queryClient.invalidateQueries({ queryKey: queryKeys.tags }),
      ]),
  })
}

export function useCreateLink(workspaceId: number) {
  return useLinksMutation((input: CreateLinkInput) =>
    linksApi.create(workspaceId, input)
  )
}

export function useUpdateLink() {
  return useLinksMutation(
    ({ id, input }: { id: number; input: UpdateLinkInput }) =>
      linksApi.update(id, input)
  )
}

export function useDeleteLink() {
  return useLinksMutation((id: number) => linksApi.remove(id))
}

export function useRestoreLink() {
  return useLinksMutation((id: number) => linksApi.restore(id))
}

/** Imports a CSV file of links into a workspace, all of them or none. */
export function useImportLinks(workspaceId: number) {
  return useLinksMutation((file: Blob) => linksApi.importCsv(workspaceId, file))
}
