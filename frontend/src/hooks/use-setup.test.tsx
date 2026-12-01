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
import { useAuthStore } from '@/stores/auth-store'
import { useSetupStore } from '@/stores/setup-store'
import { queryKeys } from '@/lib/query-keys'
import {
  useSetupAdmin,
  useSetupDatabase,
  useSetupInstall,
  useSetupReview,
  useSetupServer,
  useSetupStatus,
  useSetupUnlock,
} from './use-setup'

function setup<T>(hook: () => T) {
  const queryClient = makeQueryClient()
  const view = renderHook(hook, { wrapper: wrapperFor(queryClient) })
  return { queryClient, ...view }
}

describe('setup wizard hooks', () => {
  it('reads the status', async () => {
    mockFetch(jsonResponse({ setup_required: true }))
    const { result } = setup(useSetupStatus)
    await waitFor(() =>
      expect(result.current.data).toEqual({ setup_required: true })
    )
  })

  it('walks through every step and installs', async () => {
    const fetch = mockFetch(
      jsonResponse({ csrf_token: 'setup-csrf' }),
      noContent(),
      noContent(),
      noContent(),
      jsonResponse({ public_url: 'https://app.example.com', joined: false })
    )
    const { result, queryClient } = setup(() => ({
      unlock: useSetupUnlock(),
      server: useSetupServer(),
      database: useSetupDatabase(),
      admin: useSetupAdmin(),
      install: useSetupInstall(),
    }))
    queryClient.setQueryData(queryKeys.setupStatus, { setup_required: true })
    queryClient.setQueryData(queryKeys.setupReview, { admin_email: 'x' })

    await act(() => result.current.unlock.mutateAsync('secret'))
    expect(useAuthStore.getState().csrfToken).toBe('setup-csrf')
    expect(useSetupStore.getState().completed).toEqual([1])

    await act(() =>
      result.current.server.mutateAsync({
        public_url: 'https://app.example.com',
        bind_host: '127.0.0.1',
        port: 8080,
        behind_proxy: true,
      })
    )
    expect(callOf(fetch, 1).headers['X-CSRF-Token']).toBe('setup-csrf')
    await act(() =>
      result.current.database.mutateAsync({ kind: 'sqlite', path: 'a.db' })
    )
    await act(() =>
      result.current.admin.mutateAsync({
        name: 'Ada',
        email: 'a@example.com',
        password: 'long-enough-pw',
      })
    )
    expect(useSetupStore.getState().completed).toEqual([1, 2, 3, 4])

    await act(() => result.current.install.mutateAsync())
    expect(queryClient.getQueryData(queryKeys.setupStatus)).toEqual({
      setup_required: false,
    })
    expect(queryClient.getQueryData(queryKeys.setupReview)).toBeUndefined()
    expect(useSetupStore.getState().completed).toEqual([])
    expect(useAuthStore.getState().csrfToken).toBeNull()
  })

  it('does not advance when a step is rejected', async () => {
    mockFetch(
      problemResponse(401, { detail: 'Wrong secret.' }),
      problemResponse(422, { errors: { port: 'must be between 1 and 65535' } })
    )
    const { result } = setup(() => ({
      unlock: useSetupUnlock(),
      server: useSetupServer(),
    }))
    await act(() => result.current.unlock.mutateAsync('nope').catch(() => {}))
    await act(() =>
      result.current.server
        .mutateAsync({
          public_url: 'https://x',
          bind_host: 'h',
          port: 0,
          behind_proxy: false,
        })
        .catch(() => {})
    )
    expect(useSetupStore.getState().completed).toEqual([])
    expect(useAuthStore.getState().csrfToken).toBeNull()
  })

  it('loads the review', async () => {
    const review = {
      public_url: 'https://app.example.com',
      bind_host: '0.0.0.0',
      port: 8080,
      behind_proxy: false,
      database: 'sqlite:data/hywarp.db',
      admin_email: 'a@example.com',
    }
    mockFetch(jsonResponse(review))
    const { result } = setup(useSetupReview)
    await waitFor(() => expect(result.current.data).toEqual(review))
  })
})
