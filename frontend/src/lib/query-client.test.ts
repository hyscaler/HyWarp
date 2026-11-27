import { describe, expect, it, vi } from 'vitest'
import { ApiError } from '@/api/errors'
import {
  createQueryClient,
  createUnauthorizedHandler,
  needsSignIn,
  shouldRetry,
} from './query-client'

describe('shouldRetry', () => {
  it('never retries client errors', () => {
    expect(shouldRetry(0, new ApiError(400))).toBe(false)
    expect(shouldRetry(0, new ApiError(401))).toBe(false)
    expect(shouldRetry(0, new ApiError(499))).toBe(false)
  })

  it('retries network and server errors twice', () => {
    expect(shouldRetry(0, new ApiError(0))).toBe(true)
    expect(shouldRetry(1, new ApiError(503))).toBe(true)
    expect(shouldRetry(2, new ApiError(503))).toBe(false)
    expect(shouldRetry(0, new Error('boom'))).toBe(true)
  })
})

describe('needsSignIn', () => {
  it('is true for 401 unless the caller expects it', () => {
    expect(needsSignIn(new ApiError(401))).toBe(true)
    expect(needsSignIn(new ApiError(401), {})).toBe(true)
    expect(needsSignIn(new ApiError(401), { skipAuthRedirect: true })).toBe(
      false
    )
    expect(needsSignIn(new ApiError(403))).toBe(false)
  })
})

describe('createQueryClient', () => {
  it('reports 401 from queries unless skipped', async () => {
    const onUnauthorized = vi.fn()
    const client = createQueryClient({ onUnauthorized })
    const fail = () => Promise.reject(new ApiError(401))

    await client.fetchQuery({ queryKey: ['a'], queryFn: fail }).catch(() => {})
    expect(onUnauthorized).toHaveBeenCalledTimes(1)

    await client
      .fetchQuery({
        queryKey: ['b'],
        queryFn: fail,
        meta: { skipAuthRedirect: true },
      })
      .catch(() => {})
    await client
      .fetchQuery({
        queryKey: ['c'],
        queryFn: () => Promise.reject(new ApiError(404)),
      })
      .catch(() => {})
    expect(onUnauthorized).toHaveBeenCalledTimes(1)
  })

  it('reports 401 from mutations unless skipped', async () => {
    const onUnauthorized = vi.fn()
    const client = createQueryClient({ onUnauthorized })
    const cache = client.getMutationCache()
    const run = (meta?: { skipAuthRedirect: boolean }) =>
      cache
        .build(client, {
          mutationFn: () => Promise.reject(new ApiError(401)),
          meta,
        })
        .execute(undefined)
        .catch(() => {})

    await run()
    expect(onUnauthorized).toHaveBeenCalledTimes(1)
    await run({ skipAuthRedirect: true })
    expect(onUnauthorized).toHaveBeenCalledTimes(1)
  })

  it('uses the retry policy and no mutation retries', () => {
    const client = createQueryClient({ onUnauthorized: vi.fn() })
    const defaults = client.getDefaultOptions()
    expect(defaults.queries?.retry).toBe(shouldRetry)
    expect(defaults.mutations?.retry).toBe(false)
  })
})

describe('createUnauthorizedHandler', () => {
  const setup = (pathname: string, href = pathname) => {
    const deps = {
      getLocation: () => ({ pathname, href }),
      isPublicPath: (p: string) => p === '/sign-in',
      clear: vi.fn(),
      goToSignIn: vi.fn(),
    }
    return { deps, handle: createUnauthorizedHandler(deps) }
  }

  it('clears the session and goes to sign-in with a way back', () => {
    const { deps, handle } = setup('/users', '/users?page=2')
    handle()
    expect(deps.clear).toHaveBeenCalled()
    expect(deps.goToSignIn).toHaveBeenCalledWith('/users?page=2')
  })

  it('stays on public pages', () => {
    const { deps, handle } = setup('/sign-in')
    handle()
    expect(deps.clear).toHaveBeenCalled()
    expect(deps.goToSignIn).not.toHaveBeenCalled()
  })
})
