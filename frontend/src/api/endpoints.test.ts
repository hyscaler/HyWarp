import {
  callOf,
  jsonResponse,
  makeSession,
  makeUser,
  mockFetch,
  noContent,
} from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { authApi, isMfaRequired } from './auth'
import { meApi } from './me'
import { setupApi } from './setup'
import { MAX_PER_PAGE, usersApi } from './users'

describe('setupApi', () => {
  it('calls every setup endpoint as documented', async () => {
    const review = {
      public_url: 'https://app.example.com',
      bind_host: '127.0.0.1',
      port: 8080,
      behind_proxy: true,
      database: 'sqlite:///srv/app/data/hywarp.db',
      admin_email: 'a@example.com',
    }
    const fetch = mockFetch(
      jsonResponse({ setup_required: true }),
      jsonResponse({ csrf_token: 'setup-csrf' }),
      noContent(),
      noContent(),
      noContent(),
      jsonResponse(review),
      jsonResponse({ public_url: 'https://app.example.com', joined: false })
    )

    await expect(setupApi.status()).resolves.toEqual({ setup_required: true })
    await expect(setupApi.unlock('s3cret')).resolves.toEqual({
      csrf_token: 'setup-csrf',
    })
    await setupApi.server({
      public_url: 'https://app.example.com',
      bind_host: '127.0.0.1',
      port: 8080,
      behind_proxy: true,
    })
    await setupApi.database({ kind: 'sqlite', path: 'data/hywarp.db' })
    await setupApi.admin({ name: 'A', email: 'a@example.com', password: 'x' })
    await expect(setupApi.review()).resolves.toEqual(review)
    await expect(setupApi.install()).resolves.toEqual({
      public_url: 'https://app.example.com',
      joined: false,
    })

    const calls = fetch.mock.calls.map((_, i) => callOf(fetch, i))
    expect(calls.map((c) => [c.init.method, c.url])).toEqual([
      ['GET', '/api/v1/setup/status'],
      ['POST', '/api/v1/setup/unlock'],
      ['POST', '/api/v1/setup/server'],
      ['POST', '/api/v1/setup/database'],
      ['POST', '/api/v1/setup/admin'],
      ['GET', '/api/v1/setup/review'],
      ['POST', '/api/v1/setup/install'],
    ])
    expect(calls[1].body).toEqual({ secret: 's3cret' })
    expect(calls[2].body).toEqual({
      public_url: 'https://app.example.com',
      bind_host: '127.0.0.1',
      port: 8080,
      behind_proxy: true,
    })
    expect(calls[3].body).toEqual({ kind: 'sqlite', path: 'data/hywarp.db' })
    expect(calls[4].body).toEqual({
      name: 'A',
      email: 'a@example.com',
      password: 'x',
    })
    expect(calls[6].body).toEqual({})
  })
})

describe('authApi', () => {
  it('logs in, verifies TOTP, reads the session and logs out', async () => {
    const session = makeSession()
    const fetch = mockFetch(
      jsonResponse(session),
      jsonResponse(session),
      jsonResponse(session),
      noContent()
    )
    await expect(
      authApi.login({ email: 'a@example.com', password: 'pw' })
    ).resolves.toEqual(session)
    await expect(authApi.loginTotp('123456')).resolves.toEqual(session)
    await expect(authApi.session()).resolves.toEqual(session)
    await expect(authApi.logout()).resolves.toBeUndefined()

    expect(callOf(fetch, 0).url).toBe('/api/v1/auth/login')
    expect(callOf(fetch, 0).body).toEqual({
      email: 'a@example.com',
      password: 'pw',
    })
    expect(callOf(fetch, 1).url).toBe('/api/v1/auth/login/totp')
    expect(callOf(fetch, 1).body).toEqual({ code: '123456' })
    expect(callOf(fetch, 2).init.method).toBe('GET')
    expect(callOf(fetch, 2).url).toBe('/api/v1/auth/session')
    expect(callOf(fetch, 3).init.method).toBe('POST')
    expect(callOf(fetch, 3).url).toBe('/api/v1/auth/logout')
  })

  it('tells an MFA challenge from a session', () => {
    expect(isMfaRequired({ mfa_required: true })).toBe(true)
    expect(isMfaRequired(makeSession())).toBe(false)
  })
})

describe('meApi', () => {
  it('calls the signed-in user endpoints', async () => {
    const user = makeUser()
    const fetch = mockFetch(
      jsonResponse(user),
      noContent(),
      jsonResponse({ secret: 'ABC', otpauth_url: 'otpauth://totp/x' }),
      jsonResponse({ ...user, totp_enabled: true }),
      jsonResponse(user)
    )
    await expect(meApi.updateProfile('New')).resolves.toEqual(user)
    await meApi.changePassword('old', 'new-password-123')
    await expect(meApi.totpSetup()).resolves.toEqual({
      secret: 'ABC',
      otpauth_url: 'otpauth://totp/x',
    })
    await meApi.totpEnable('123456')
    await meApi.totpDisable('pw')

    expect(callOf(fetch, 0)).toMatchObject({
      url: '/api/v1/me',
      body: { name: 'New' },
    })
    expect(callOf(fetch, 0).init.method).toBe('PATCH')
    expect(callOf(fetch, 1)).toMatchObject({
      url: '/api/v1/me/password',
      body: { current_password: 'old', new_password: 'new-password-123' },
    })
    expect(callOf(fetch, 2).url).toBe('/api/v1/me/totp/setup')
    expect(callOf(fetch, 2).body).toBeUndefined()
    expect(callOf(fetch, 3)).toMatchObject({
      url: '/api/v1/me/totp/enable',
      body: { code: '123456' },
    })
    expect(callOf(fetch, 4)).toMatchObject({
      url: '/api/v1/me/totp/disable',
      body: { password: 'pw' },
    })
  })
})

describe('usersApi', () => {
  it('lists with page and per_page', async () => {
    const page = { items: [makeUser()], total: 1, page: 2, per_page: 20 }
    const fetch = mockFetch(jsonResponse(page))
    await expect(usersApi.list(2, 20)).resolves.toEqual(page)
    expect(callOf(fetch).url).toBe('/api/v1/users?page=2&per_page=20')
  })

  it('clamps paging to what the server accepts', async () => {
    const fetch = mockFetch(jsonResponse({}), jsonResponse({}))
    await usersApi.list(0, 500)
    await usersApi.list(1.7, 0)
    expect(callOf(fetch, 0).url).toBe(
      `/api/v1/users?page=1&per_page=${MAX_PER_PAGE}`
    )
    expect(callOf(fetch, 1).url).toBe('/api/v1/users?page=1&per_page=1')
  })

  it('creates, updates and deletes', async () => {
    const user = makeUser({ id: 7 })
    const fetch = mockFetch(
      jsonResponse(user, 201),
      jsonResponse(user),
      noContent()
    )
    const input = {
      email: 'b@example.com',
      name: 'B',
      role: 'member' as const,
      password: 'long-enough-pw',
    }
    await expect(usersApi.create(input)).resolves.toEqual(user)
    await usersApi.update(7, { disabled: true })
    await usersApi.remove(7)

    expect(callOf(fetch, 0)).toMatchObject({
      url: '/api/v1/users',
      body: input,
    })
    expect(callOf(fetch, 1)).toMatchObject({
      url: '/api/v1/users/7',
      body: { disabled: true },
    })
    expect(callOf(fetch, 1).init.method).toBe('PATCH')
    expect(callOf(fetch, 2).url).toBe('/api/v1/users/7')
    expect(callOf(fetch, 2).init.method).toBe('DELETE')
  })
})
