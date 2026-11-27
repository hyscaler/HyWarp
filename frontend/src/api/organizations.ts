import { api } from './client'
import type {
  CreateOrganizationInput,
  DeletedWorkspace,
  Invitation,
  InvitationLookup,
  InviteInput,
  Member,
  MembershipVersion,
  OrganizationVersion,
  UpdateOrganizationInput,
  Workspace,
  WorkspaceRole,
} from './types'

const base = (id: number) => `/organizations/${id}`

export const organizationsApi = {
  create: (input: CreateOrganizationInput) =>
    api.post<Workspace>('/organizations', input),
  deleted: (signal?: AbortSignal) =>
    api.get<{ items: DeletedWorkspace[] }>('/organizations/deleted', signal),
  get: (id: number, signal?: AbortSignal) =>
    api.get<Workspace>(base(id), signal),
  update: (id: number, input: UpdateOrganizationInput) =>
    api.patch<Workspace>(base(id), input),
  remove: (id: number) => api.delete<void>(base(id)),
  restore: (id: number) => api.post<Workspace>(`${base(id)}/restore`),
  history: (id: number, signal?: AbortSignal) =>
    api.get<{ items: OrganizationVersion[] }>(`${base(id)}/history`, signal),
  members: (id: number, signal?: AbortSignal) =>
    api.get<{ items: Member[] }>(`${base(id)}/members`, signal),
  setRole: (id: number, userId: number, role: WorkspaceRole) =>
    api.patch<Member>(`${base(id)}/members/${userId}`, { role }),
  removeMember: (id: number, userId: number) =>
    api.delete<void>(`${base(id)}/members/${userId}`),
  membersHistory: (id: number, signal?: AbortSignal) =>
    api.get<{ items: MembershipVersion[] }>(
      `${base(id)}/members/history`,
      signal
    ),
  invitations: (id: number, signal?: AbortSignal) =>
    api.get<{ items: Invitation[] }>(`${base(id)}/invitations`, signal),
  invite: (id: number, input: InviteInput) =>
    api.post<Invitation>(`${base(id)}/invitations`, input),
  revokeInvitation: (id: number, invitationId: number) =>
    api.delete<void>(`${base(id)}/invitations/${invitationId}`),
}

export const invitationsApi = {
  lookup: (token: string) =>
    api.post<InvitationLookup>('/invitations/lookup', { token }),
  accept: (token: string) =>
    api.post<Workspace>('/invitations/accept', { token }),
}
