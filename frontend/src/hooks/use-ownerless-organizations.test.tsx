import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  noContent,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { queryKeys } from '@/lib/query-keys'
import {
  useAppointOwner,
  useOwnerlessOrganizations,
} from './use-ownerless-organizations'

const ownerless = {
  items: [
    {
      id: 5,
      name: 'Acme',
      slug: 'acme',
      created_at: 1,
      members: [
        {
          user_id: 2,
          email: 'v@example.com',
          name: 'Vi',
          role: 'viewer',
          created_at: 1,
          updated_at: 1,
          created_by: 1,
          updated_by: 1,
        },
      ],
    },
  ],
}

describe('useOwnerlessOrganizations', () => {
  it('loads the organizations without an owner', async () => {
    const fetch = mockFetch(jsonResponse(ownerless))
    const { result } = renderHook(() => useOwnerlessOrganizations(), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() => expect(result.current.data).toEqual(ownerless))
    expect(callOf(fetch).url).toBe('/api/v1/admin/organizations/ownerless')
  })
})

describe('useAppointOwner', () => {
  it('appoints and refreshes the list', async () => {
    const queryClient = makeQueryClient()
    queryClient.setQueryData(queryKeys.ownerlessOrganizations, ownerless)
    const fetch = mockFetch(noContent())
    const { result } = renderHook(() => useAppointOwner(), {
      wrapper: wrapperFor(queryClient),
    })
    await act(() => result.current.mutateAsync({ id: 5, userId: 2 }))
    expect(callOf(fetch)).toMatchObject({
      url: '/api/v1/admin/organizations/5/owner',
      init: { method: 'POST' },
      body: { user_id: 2 },
    })
    expect(
      queryClient.getQueryState(queryKeys.ownerlessOrganizations)?.isInvalidated
    ).toBe(true)
  })
})
