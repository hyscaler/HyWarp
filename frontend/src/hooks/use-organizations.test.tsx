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
  useCreateOrganization,
  useDeletedOrganizations,
  useDeleteOrganization,
  useInvitationLookup,
  useInvitations,
  useInvite,
  useMembers,
  useOrganization,
  useRemoveMember,
  useRestoreOrganization,
  useRevokeInvitation,
  useSetMemberRole,
  useUpdateOrganization,
} from './use-organizations'

const org = {
  id: 5,
  kind: 'organization',
  name: 'Acme',
  slug: 'acme',
  role: 'owner',
  created_at: 1,
}

describe('organization queries', () => {
  it('read an organization, its members, invitations and deleted ones', async () => {
    const fetch = mockFetch(
      jsonResponse(org),
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] }),
      jsonResponse({ items: [] })
    )
    const wrapper = wrapperFor(makeQueryClient())
    const one = renderHook(() => useOrganization(5), { wrapper })
    await waitFor(() => expect(one.result.current.isSuccess).toBe(true))
    const members = renderHook(() => useMembers(5), { wrapper })
    await waitFor(() => expect(members.result.current.isSuccess).toBe(true))
    const invitations = renderHook(() => useInvitations(5, true), { wrapper })
    await waitFor(() => expect(invitations.result.current.isSuccess).toBe(true))
    const deleted = renderHook(() => useDeletedOrganizations(), { wrapper })
    await waitFor(() => expect(deleted.result.current.isSuccess).toBe(true))
    expect(fetch.mock.calls.map((_, i) => callOf(fetch, i).url)).toEqual([
      '/api/v1/organizations/5',
      '/api/v1/organizations/5/members',
      '/api/v1/organizations/5/invitations',
      '/api/v1/organizations/deleted',
    ])
  })

  it('wait for permission to see invitations', () => {
    const fetch = mockFetch()
    const { result } = renderHook(() => useInvitations(5, false), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    expect(result.current.fetchStatus).toBe('idle')
    expect(fetch).not.toHaveBeenCalled()
  })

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
    ])
  })
})
