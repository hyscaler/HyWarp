import {
  jsonResponse,
  makeQueryClient,
  makeSession,
  makeUser,
  mockFetch,
  callOf,
} from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import type { Session } from '@/api/types'
import { useAuthStore } from '@/stores/auth-store'
import {
  clearSession,
  sessionQueryOptions,
  setupReviewQueryOptions,
  setupStatusQueryOptions,
  storeCurrentUser,
  storeSession,
  usersQueryOptions,
} from './queries'
import { queryKeys } from './query-keys'

describe('query options', () => {
  it('loads the setup status and review', async () => {
    const queryClient = makeQueryClient()
    mockFetch(
      jsonResponse({ setup_required: true }),
      jsonResponse({ admin_email: 'a@example.com' })
    )
    await expect(
      queryClient.fetchQuery(setupStatusQueryOptions)
    ).resolves.toEqual({ setup_required: true })
    await expect(
      queryClient.fetchQuery(setupReviewQueryOptions)
    ).resolves.toEqual({ admin_email: 'a@example.com' })
    expect(setupStatusQueryOptions.meta).toEqual({ skipAuthRedirect: true })
    expect(setupReviewQueryOptions.meta).toEqual({ skipAuthRedirect: true })
  })

  it('stores the session it loads', async () => {
    const queryClient = makeQueryClient()
    const session = makeSession()
    mockFetch(jsonResponse(session))
    await expect(queryClient.fetchQuery(sessionQueryOptions)).resolves.toEqual(
      session
    )
    expect(useAuthStore.getState().user).toEqual(session.user)
    expect(useAuthStore.getState().csrfToken).toBe(session.csrf_token)
  })

  it('pages users', async () => {
    const queryClient = makeQueryClient()
    const fetch = mockFetch(
      jsonResponse({ items: [], total: 0, page: 3, per_page: 10 })
    )
    const options = usersQueryOptions(3, 10)
    expect(options.queryKey).toEqual(queryKeys.usersPage(3, 10))
    await queryClient.fetchQuery(options)
    expect(callOf(fetch).url).toBe('/api/v1/users?page=3&per_page=10')
  })
})

describe('session cache helpers', () => {
  it('stores a session in both places', () => {
    const queryClient = makeQueryClient()
    const session = makeSession()
    storeSession(queryClient, session)
    expect(queryClient.getQueryData(queryKeys.session)).toEqual(session)
    expect(useAuthStore.getState().csrfToken).toBe('csrf-1')
  })

  it('replaces the current user only when the ids match', () => {
    const queryClient = makeQueryClient()
    storeCurrentUser(queryClient, makeUser())
    expect(queryClient.getQueryData(queryKeys.session)).toBeUndefined()

    storeSession(queryClient, makeSession())
    storeCurrentUser(queryClient, makeUser({ id: 99, name: 'Other' }))
    expect(
      queryClient.getQueryData<Session>(queryKeys.session)?.user.name
    ).toBe('Ada Admin')

    storeCurrentUser(queryClient, makeUser({ name: 'Renamed' }))
    const cached = queryClient.getQueryData<Session>(queryKeys.session)
    expect(cached?.user.name).toBe('Renamed')
    expect(cached?.csrf_token).toBe('csrf-1')
    expect(useAuthStore.getState().user?.name).toBe('Renamed')
  })

  it('stops requiring two-factor sign-in once it is on', () => {
    const queryClient = makeQueryClient()
    const required = { ...makeSession(), totp_required: true }
    storeSession(queryClient, required)
    storeCurrentUser(queryClient, makeUser({ name: 'Still off' }))
    expect(
      queryClient.getQueryData<Session>(queryKeys.session)?.totp_required
    ).toBe(true)
    storeCurrentUser(queryClient, makeUser({ totp_enabled: true }))
    expect(
      queryClient.getQueryData<Session>(queryKeys.session)?.totp_required
    ).toBe(false)
  })

  it('clears the session and user lists', () => {
    const queryClient = makeQueryClient()
    storeSession(queryClient, makeSession())
    queryClient.setQueryData(queryKeys.usersPage(1, 20), { items: [] })
    queryClient.setQueryData(queryKeys.setupStatus, { setup_required: false })
    queryClient.setQueryData(queryKeys.workspaces, { items: [] })
    queryClient.setQueryData(queryKeys.linksPage(1, '', '', 1, 20), {
      items: [],
    })
    queryClient.setQueryData(queryKeys.organizationMembers(2), { items: [] })
    clearSession(queryClient)
    expect(queryClient.getQueryData(queryKeys.workspaces)).toBeUndefined()
    expect(
      queryClient.getQueryData(queryKeys.linksPage(1, '', '', 1, 20))
    ).toBeUndefined()
    expect(
      queryClient.getQueryData(queryKeys.organizationMembers(2))
    ).toBeUndefined()
    expect(queryClient.getQueryData(queryKeys.session)).toBeUndefined()
    expect(queryClient.getQueryData(queryKeys.usersPage(1, 20))).toBeUndefined()
    expect(queryClient.getQueryData(queryKeys.setupStatus)).toEqual({
      setup_required: false,
    })
    expect(useAuthStore.getState().csrfToken).toBeNull()
  })
})
