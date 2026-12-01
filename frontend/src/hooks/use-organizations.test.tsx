import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  noContent,
  problemResponse,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { queryKeys } from '@/lib/query-keys'
import {
  useAcceptInvitation,
  useActivity,
  useCreateOrganization,
  useDeletedOrganizations,
  useDeleteOrganization,
  useInvitationLookup,
  useInvitations,
  useInvite,
  useMembers,
  useOrganization,
  useRemoveLogo,
  useRemoveMember,
  useResendInvitation,
  useRestoreOrganization,
  useRevokeInvitation,
  useSetLinkDefaults,
  useSetLogo,
  useSetMemberRole,
  useTransferOwnership,
  useUpdateOrganization,
} from './use-organizations'

const org = {
  id: 5,
  kind: 'organization',
  name: 'Acme',
  slug: 'acme',
  role: 'owner',
  created_at: 1,
  description: '',
  logo: null,
}
const empty = { items: [], total: 0, page: 1, per_page: 20 }

describe('organization queries', () => {
  it('read an organization, its members, invitations, activity and deleted ones', async () => {
    const fetch = mockFetch(
      jsonResponse(org),
      jsonResponse(empty),
      jsonResponse(empty),
      jsonResponse(empty),
      jsonResponse({ items: [] })
    )
    const wrapper = wrapperFor(makeQueryClient())
    const one = renderHook(() => useOrganization(5), { wrapper })
    await waitFor(() => expect(one.result.current.isSuccess).toBe(true))
    const members = renderHook(() => useMembers(5, 'ada', 2, 20), { wrapper })
    await waitFor(() => expect(members.result.current.isSuccess).toBe(true))
    const invitations = renderHook(() => useInvitations(5, 1, 20, true), {
      wrapper,
    })
    await waitFor(() => expect(invitations.result.current.isSuccess).toBe(true))
    const activity = renderHook(() => useActivity(5, 3, 50, true), { wrapper })
    await waitFor(() => expect(activity.result.current.isSuccess).toBe(true))
    const deleted = renderHook(() => useDeletedOrganizations(), { wrapper })
    await waitFor(() => expect(deleted.result.current.isSuccess).toBe(true))
    expect(fetch.mock.calls.map((_, i) => callOf(fetch, i).url)).toEqual([
      '/api/v1/organizations/5',
      '/api/v1/organizations/5/members?page=2&per_page=20&q=ada',
      '/api/v1/organizations/5/invitations?page=1&per_page=20',
      '/api/v1/organizations/5/activity?page=3&per_page=50',
      '/api/v1/organizations/deleted',
    ])
  })

  it('wait for permission to see invitations and activity', () => {
    const fetch = mockFetch()
    const wrapper = wrapperFor(makeQueryClient())
    const invitations = renderHook(() => useInvitations(5, 1, 20, false), {
      wrapper,
    })
    const activity = renderHook(() => useActivity(5, 1, 20, false), { wrapper })
    expect(invitations.result.current.fetchStatus).toBe('idle')
    expect(activity.result.current.fetchStatus).toBe('idle')
    expect(fetch).not.toHaveBeenCalled()
  })

  it('look at the invitations again while an email is on its way', async () => {
    const invitation = { id: 9, email: 'a@example.com', send_status: 'pending' }
    const fetch = mockFetch(
      jsonResponse({ ...empty, items: [invitation], total: 1 }),
      jsonResponse({
        ...empty,
        items: [{ ...invitation, send_status: 'sent' }],
        total: 1,
      })
    )
    const { result } = renderHook(() => useInvitations(5, 1, 20, true), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(
      () => expect(result.current.data?.items[0]?.send_status).toBe('sent'),
      { timeout: 5000 }
    )
    // Settled: no third look.
    await new Promise((resolve) => setTimeout(resolve, 2200))
    expect(fetch).toHaveBeenCalledTimes(2)
  }, 10_000)

  it('look an invitation up once, without retrying a refusal', async () => {
    const fetch = mockFetch(
      problemResponse(400, { detail: 'This invitation is no longer valid.' })
    )
    const { result } = renderHook(() => useInvitationLookup('tok'), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() => expect(result.current.isError).toBe(true))
    expect(fetch).toHaveBeenCalledTimes(1)
    expect(callOf(fetch, 0)).toMatchObject({
      url: '/api/v1/invitations/lookup',
      body: { token: 'tok' },
    })
  })
})

describe('organization mutations', () => {
  it('write and refresh the workspaces and every organization query', async () => {
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.workspaces, { items: [] })
    queryClient.setQueryData(queryKeys.organizationMembers(5), { items: [] })
    const fetch = mockFetch(
      jsonResponse(org, 201),
      jsonResponse(org),
      noContent(),
      jsonResponse(org),
      jsonResponse({ user_id: 2 }),
      noContent(),
      jsonResponse({ id: 9 }, 201),
      noContent(),
      jsonResponse(org),
      jsonResponse({ id: 9 }),
      jsonResponse(org),
      noContent(),
      jsonResponse(org),
      jsonResponse(org)
    )
    const wrapper = wrapperFor(queryClient)
    const run = async <T,>(
      use: () => T,
      call: (hook: T) => Promise<unknown>
    ) => {
      const { result } = renderHook(use, { wrapper })
      await act(() => call(result.current))
    }
    await run(useCreateOrganization, (h) => h.mutateAsync({ name: 'Acme' }))
    expect(queryClient.getQueryState(queryKeys.workspaces)?.isInvalidated).toBe(
      true
    )
    expect(
      queryClient.getQueryState(queryKeys.organizationMembers(5))?.isInvalidated
    ).toBe(true)
    await run(
      () => useUpdateOrganization(5),
      (h) => h.mutateAsync({ name: 'Acme Inc' })
    )
    await run(useDeleteOrganization, (h) => h.mutateAsync(5))
    await run(useRestoreOrganization, (h) => h.mutateAsync(5))
    await run(
      () => useSetMemberRole(5),
      (h) => h.mutateAsync({ userId: 2, role: 'admin' })
    )
    await run(
      () => useRemoveMember(5),
      (h) => h.mutateAsync(2)
    )
    await run(
      () => useInvite(5),
      (h) => h.mutateAsync({ email: 'a@example.com', role: 'viewer' })
    )
    await run(
      () => useRevokeInvitation(5),
      (h) => h.mutateAsync(9)
    )
    await run(useAcceptInvitation, (h) => h.mutateAsync('tok'))
    await run(
      () => useResendInvitation(5),
      (h) => h.mutateAsync(9)
    )
    await run(
      () => useSetLogo(5),
      (h) => h.mutateAsync(new Blob(['png']))
    )
    await run(
      () => useRemoveLogo(5),
      (h) => h.mutateAsync()
    )
    await run(
      () => useTransferOwnership(5),
      (h) => h.mutateAsync(2)
    )
    await run(
      () => useSetLinkDefaults(5),
      (h) =>
        h.mutateAsync({
          expiry_days: 30,
          mobile_only: false,
          members_custom_slugs: true,
        })
    )
    expect(callOf(fetch, 13).body).toEqual({
      expiry_days: 30,
      mobile_only: false,
      members_custom_slugs: true,
    })
    expect(
      fetch.mock.calls.map((_, i) => [
        callOf(fetch, i).init.method,
        callOf(fetch, i).url,
      ])
    ).toEqual([
      ['POST', '/api/v1/organizations'],
      ['PATCH', '/api/v1/organizations/5'],
      ['DELETE', '/api/v1/organizations/5'],
      ['POST', '/api/v1/organizations/5/restore'],
      ['PATCH', '/api/v1/organizations/5/members/2'],
      ['DELETE', '/api/v1/organizations/5/members/2'],
      ['POST', '/api/v1/organizations/5/invitations'],
      ['DELETE', '/api/v1/organizations/5/invitations/9'],
      ['POST', '/api/v1/invitations/accept'],
      ['POST', '/api/v1/organizations/5/invitations/9/resend'],
      ['PUT', '/api/v1/organizations/5/logo'],
      ['DELETE', '/api/v1/organizations/5/logo'],
      ['POST', '/api/v1/organizations/5/transfer'],
      ['PUT', '/api/v1/organizations/5/link-defaults'],
    ])
  })
})
