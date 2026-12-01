import { api, request } from './client'
import type {
  Activity,
  CreateOrganizationInput,
  DeletedWorkspace,
  Invitation,
  LinkDefaults,
  InvitationLookup,
  InviteInput,
  Member,
  MembershipVersion,
  OrganizationVersion,
  Page,
  UpdateOrganizationInput,
  Workspace,
  WorkspaceRole,
} from './types'
import { MAX_PER_PAGE } from './users'

const base = (id: number) => `/organizations/${id}`

/** Largest logo the server takes, in bytes. */
export const LOGO_MAX_BYTES = 256 * 1024

/** The image types a logo may have; the server decides by the file's bytes. */
export const LOGO_TYPES = ['image/png', 'image/jpeg', 'image/webp'] as const

function pageParams(page: number, perPage: number): URLSearchParams {
  return new URLSearchParams({
    page: String(Math.max(1, Math.trunc(page))),
    per_page: String(Math.min(MAX_PER_PAGE, Math.max(1, Math.trunc(perPage)))),
  })
}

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
  /** Sets the logo from an image file; its bytes decide what it is. */
  setLogo: (id: number, file: Blob) =>
    request<Workspace>('PUT', `${base(id)}/logo`, {
      raw: { body: file, contentType: 'application/octet-stream' },
    }),
  removeLogo: (id: number) => api.delete<void>(`${base(id)}/logo`),
  /** Makes another member the owner; the caller becomes an admin. */
  transfer: (id: number, userId: number) =>
    api.post<Workspace>(`${base(id)}/transfer`, { user_id: userId }),
  members: (
    id: number,
    query: { q: string; page: number; perPage: number },
    signal?: AbortSignal
  ) => {
    const params = pageParams(query.page, query.perPage)
    const q = query.q.trim()
    if (q) params.set('q', q)
    return api.get<Page<Member>>(
      `${base(id)}/members?${params.toString()}`,
      signal
    )
  },
  setRole: (id: number, userId: number, role: WorkspaceRole) =>
    api.patch<Member>(`${base(id)}/members/${userId}`, { role }),
  removeMember: (id: number, userId: number) =>
    api.delete<void>(`${base(id)}/members/${userId}`),
  membersHistory: (id: number, signal?: AbortSignal) =>
    api.get<{ items: MembershipVersion[] }>(
      `${base(id)}/members/history`,
      signal
    ),
  invitations: (
    id: number,
    page: number,
    perPage: number,
    signal?: AbortSignal
  ) =>
    api.get<Page<Invitation>>(
      `${base(id)}/invitations?${pageParams(page, perPage).toString()}`,
      signal
    ),
  invite: (id: number, input: InviteInput) =>
    api.post<Invitation>(`${base(id)}/invitations`, input),
  /** Sends an invitation again with a new link; the old link stops working. */
  resendInvitation: (id: number, invitationId: number) =>
    api.post<Invitation>(`${base(id)}/invitations/${invitationId}/resend`),
  revokeInvitation: (id: number, invitationId: number) =>
    api.delete<void>(`${base(id)}/invitations/${invitationId}`),
  setLinkDefaults: (id: number, input: LinkDefaults) =>
    api.put<Workspace>(`${base(id)}/link-defaults`, input),
  activity: (id: number, page: number, perPage: number, signal?: AbortSignal) =>
    api.get<Page<Activity>>(
      `${base(id)}/activity?${pageParams(page, perPage).toString()}`,
      signal
    ),
}

export const invitationsApi = {
  lookup: (token: string) =>
    api.post<InvitationLookup>('/invitations/lookup', { token }),
  accept: (token: string) =>
    api.post<Workspace>('/invitations/accept', { token }),
}
