import { isRedirect } from '@tanstack/react-router'
import {
  jsonResponse,
  makeQueryClient,
  makeSession,
  mockFetch,
  problemResponse,
} from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { ApiError } from '@/api/errors'
import { useSetupStore } from '@/stores/setup-store'
import {
  ensureSetupState,
  requireAdmin,
  requireTwoFactor,
  requireSession,
  requireSetupStep,
} from './guards'

async function redirectOf(promise: Promise<unknown> | (() => unknown)) {
  try {
    if (typeof promise === 'function') promise()
    else await promise
  } catch (thrown) {
    if (isRedirect(thrown)) return thrown.options
    throw thrown
  }
  return null
}

describe('ensureSetupState', () => {
  it('sends every page into the wizard while setup is required', async () => {
    const queryClient = makeQueryClient()
    const fetch = mockFetch(jsonResponse({ setup_required: true }))
    expect(
      await redirectOf(ensureSetupState(queryClient, '/users'))
    ).toMatchObject({
      to: '/installation/step-1',
    })
    expect(
      await redirectOf(ensureSetupState(queryClient, '/sign-in'))
    ).toMatchObject({
      to: '/installation/step-1',
    })
    expect(
      await redirectOf(ensureSetupState(queryClient, '/installation/step-3'))
    ).toBeNull()
    // The status is fetched once and then served from the cache.
    expect(fetch).toHaveBeenCalledTimes(1)
  })

  it('closes the wizard once installed', async () => {
    const queryClient = makeQueryClient()
    mockFetch(jsonResponse({ setup_required: false }))
    expect(
      await redirectOf(ensureSetupState(queryClient, '/installation/step-2'))
    ).toMatchObject({ to: '/sign-in' })
    expect(await redirectOf(ensureSetupState(queryClient, '/'))).toBeNull()
  })

  it('lets a failing status request surface as an error', async () => {
    const queryClient = makeQueryClient()
    mockFetch(problemResponse(500, { title: 'Server error' }))
    await expect(ensureSetupState(queryClient, '/')).rejects.toBeInstanceOf(
      ApiError
    )
  })
})

describe('requireSession', () => {
  it('returns the session', async () => {
    const queryClient = makeQueryClient()
    const session = makeSession()
    mockFetch(jsonResponse(session))
    await expect(requireSession(queryClient, '/')).resolves.toEqual(session)
  })

  it('redirects to sign-in with the current location on 401', async () => {
    const queryClient = makeQueryClient()
    mockFetch(problemResponse(401, { title: 'Unauthorized' }))
    expect(
      await redirectOf(requireSession(queryClient, '/users?page=2'))
    ).toMatchObject({ to: '/sign-in', search: { redirect: '/users?page=2' } })
  })

  it('rethrows other failures', async () => {
    const queryClient = makeQueryClient()
    mockFetch(problemResponse(503, { title: 'Unavailable' }))
    await expect(requireSession(queryClient, '/')).rejects.toMatchObject({
      status: 503,
    })
  })
})

describe('requireAdmin', () => {
  it('lets admins through and sends members to 403', async () => {
    expect(await redirectOf(() => requireAdmin(makeSession()))).toBeNull()
    expect(
      await redirectOf(() => requireAdmin(makeSession({ role: 'member' })))
    ).toMatchObject({ to: '/403' })
  })
})

describe('requireTwoFactor', () => {
  it('sends users the policy covers to turn it on', async () => {
    const required = { ...makeSession(), totp_required: true }
    expect(
      await redirectOf(() => requireTwoFactor(makeSession(), '/users'))
    ).toBeNull()
    expect(
      await redirectOf(() => requireTwoFactor(required, '/users'))
    ).toMatchObject({ to: '/settings/account' })
    expect(
      await redirectOf(() => requireTwoFactor(required, '/settings/account'))
    ).toBeNull()
  })
})

describe('requireSetupStep', () => {
  it('opens a step only after the steps before it', async () => {
    expect(await redirectOf(() => requireSetupStep(1))).toBeNull()
    expect(await redirectOf(() => requireSetupStep(3))).toMatchObject({
      to: '/installation/step-1',
    })
    useSetupStore.getState().complete(1)
    expect(await redirectOf(() => requireSetupStep(2))).toBeNull()
    expect(await redirectOf(() => requireSetupStep(5))).toMatchObject({
      to: '/installation/step-2',
    })
  })
})
