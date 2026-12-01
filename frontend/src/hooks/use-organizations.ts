import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query'
import { invitationsApi, organizationsApi } from '@/api/organizations'
import type {
  CreateOrganizationInput,
  InviteInput,
  LinkDefaults,
  UpdateOrganizationInput,
  WorkspaceRole,
} from '@/api/types'
import { queryKeys } from '@/lib/query-keys'

export function useOrganization(id: number) {
  return useQuery({
    queryKey: queryKeys.organization(id),
    queryFn: ({ signal }) => organizationsApi.get(id, signal),
  })
}

/** A page of the members whose name or email matches `q`. */
export function useMembers(
  id: number,
  q: string,
  page: number,
  perPage: number
) {
  return useQuery({
    queryKey: queryKeys.organizationMembersPage(id, q, page, perPage),
    queryFn: ({ signal }) =>
      organizationsApi.members(id, { q, page, perPage }, signal),
    placeholderData: keepPreviousData,
  })
}

/** A page of the open invitations, for admins and owners; nothing is fetched otherwise. */
export function useInvitations(
  id: number,
  page: number,
  perPage: number,
  enabled: boolean
) {
  return useQuery({
    queryKey: queryKeys.organizationInvitations(id, page, perPage),
    queryFn: ({ signal }) =>
      organizationsApi.invitations(id, page, perPage, signal),
    placeholderData: keepPreviousData,
    enabled,
    // An email on its way settles within seconds: look again until it has.
    refetchInterval: (query) =>
      query.state.data?.items.some((i) => i.send_status === 'pending')
        ? 2000
        : false,
  })
}

/** A page of what happened in the organization, for admins and owners; nothing is fetched otherwise. */
export function useActivity(
  id: number,
  page: number,
  perPage: number,
  enabled: boolean
) {
  return useQuery({
    queryKey: queryKeys.organizationActivity(id, page, perPage),
    queryFn: ({ signal }) =>
      organizationsApi.activity(id, page, perPage, signal),
    placeholderData: keepPreviousData,
    enabled,
  })
}

/** The organizations the user owned and deleted. */
export function useDeletedOrganizations() {
  return useQuery({
    queryKey: queryKeys.deletedOrganizations,
    queryFn: ({ signal }) => organizationsApi.deleted(signal),
  })
}

/** What an invitation token is for; a 400 means it is no longer usable. */
export function useInvitationLookup(token: string) {
  return useQuery({
    queryKey: queryKeys.invitation(token),
    queryFn: () => invitationsApi.lookup(token),
    retry: false,
    meta: { skipAuthRedirect: true },
  })
}

/** Every write changes the workspace list or an organization: refresh both. */
function useOrganizationMutation<TInput, TOutput>(
  mutationFn: (input: TInput) => Promise<TOutput>
) {
  const queryClient = useQueryClient()
  return useMutation({
    mutationFn,
    onSuccess: async () => {
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: queryKeys.workspaces }),
        queryClient.invalidateQueries({ queryKey: queryKeys.organizations }),
      ])
    },
  })
}

export function useCreateOrganization() {
  return useOrganizationMutation((input: CreateOrganizationInput) =>
    organizationsApi.create(input)
  )
}

export function useUpdateOrganization(id: number) {
  return useOrganizationMutation((input: UpdateOrganizationInput) =>
    organizationsApi.update(id, input)
  )
}

export function useDeleteOrganization() {
  return useOrganizationMutation((id: number) => organizationsApi.remove(id))
}

export function useRestoreOrganization() {
  return useOrganizationMutation((id: number) => organizationsApi.restore(id))
}

export function useSetMemberRole(id: number) {
  return useOrganizationMutation(
    ({ userId, role }: { userId: number; role: WorkspaceRole }) =>
      organizationsApi.setRole(id, userId, role)
  )
}

export function useRemoveMember(id: number) {
  return useOrganizationMutation((userId: number) =>
    organizationsApi.removeMember(id, userId)
  )
}

export function useInvite(id: number) {
  return useOrganizationMutation((input: InviteInput) =>
    organizationsApi.invite(id, input)
  )
}

export function useResendInvitation(id: number) {
  return useOrganizationMutation((invitationId: number) =>
    organizationsApi.resendInvitation(id, invitationId)
  )
}

/** Saves what a new link in the organization starts with; admins and owners. */
export function useSetLinkDefaults(id: number) {
  return useOrganizationMutation((input: LinkDefaults) =>
    organizationsApi.setLinkDefaults(id, input)
  )
}

export function useSetLogo(id: number) {
  return useOrganizationMutation((file: Blob) =>
    organizationsApi.setLogo(id, file)
  )
}

export function useRemoveLogo(id: number) {
  return useOrganizationMutation(() => organizationsApi.removeLogo(id))
}

export function useTransferOwnership(id: number) {
  return useOrganizationMutation((userId: number) =>
    organizationsApi.transfer(id, userId)
  )
}

export function useRevokeInvitation(id: number) {
  return useOrganizationMutation((invitationId: number) =>
    organizationsApi.revokeInvitation(id, invitationId)
  )
}

export function useAcceptInvitation() {
  return useOrganizationMutation((token: string) =>
    invitationsApi.accept(token)
  )
}
