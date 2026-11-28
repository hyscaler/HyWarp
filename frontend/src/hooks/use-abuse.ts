import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import {
  type BlockHostInput,
  type TakeDownInput,
  blockedHostsApi,
  takedownsApi,
} from '@/api/abuse'
import { queryKeys } from '@/lib/query-keys'

// Abuse controls for site admins (ADR 0016).

export function useBlockedHosts() {
  return useQuery({
    queryKey: queryKeys.liveBlockedHosts,
    queryFn: ({ signal }) => blockedHostsApi.list(signal),
  })
}

export function useDeletedBlockedHosts() {
  return useQuery({
    queryKey: queryKeys.deletedBlockedHosts,
    queryFn: ({ signal }) => blockedHostsApi.deleted(signal),
  })
}

export function useBlockedHostHistory(id: number) {
  return useQuery({
    queryKey: queryKeys.blockedHostHistory(id),
    queryFn: ({ signal }) => blockedHostsApi.history(id, signal),
  })
}

/** Every write changes both lists of blocked hosts: refresh them. */
function useBlockedHostsMutation<TInput, TOutput>(
  mutationFn: (input: TInput) => Promise<TOutput>
) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: () =>
      queryClient.invalidateQueries({ queryKey: queryKeys.blockedHosts }),
  })
}

export function useBlockHost() {
  return useBlockedHostsMutation((input: BlockHostInput) =>
    blockedHostsApi.create(input)
  )
}

export function useUnblockHost() {
  return useBlockedHostsMutation((id: number) => blockedHostsApi.remove(id))
}

export function useRestoreBlockedHost() {
  return useBlockedHostsMutation((id: number) => blockedHostsApi.restore(id))
}

export function useTakedowns() {
  return useQuery({
    queryKey: queryKeys.liveTakedowns,
    queryFn: ({ signal }) => takedownsApi.list(signal),
  })
}

export function useLiftedTakedowns() {
  return useQuery({
    queryKey: queryKeys.liftedTakedowns,
    queryFn: ({ signal }) => takedownsApi.lifted(signal),
  })
}

export function useTakedownHistory(id: number) {
  return useQuery({
    queryKey: queryKeys.takedownHistory(id),
    queryFn: ({ signal }) => takedownsApi.history(id, signal),
  })
}

/** Every write changes the takedown lists and how a link shows: refresh both. */
function useTakedownsMutation<TInput, TOutput>(
  mutationFn: (input: TInput) => Promise<TOutput>
) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.takedowns }),
        queryClient.invalidateQueries({ queryKey: queryKeys.links }),
      ]),
  })
}

export function useTakeDown() {
  return useTakedownsMutation((input: TakeDownInput) =>
    takedownsApi.create(input)
  )
}

export function useLiftTakedown() {
  return useTakedownsMutation((id: number) => takedownsApi.lift(id))
}

export function useRestoreTakedown() {
  return useTakedownsMutation((id: number) => takedownsApi.restore(id))
}
