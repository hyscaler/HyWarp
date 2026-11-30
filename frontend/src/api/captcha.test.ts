import { callOf, jsonResponse, makeSession, mockFetch } from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { authApi } from './auth'
import { captchaApi, captchaError } from './captcha'
import { emailApi } from './email'
import { ApiError } from './errors'
import { signUpApi } from './sign-up'

describe('captchaApi', () => {
  it('asks whether the forms carry a challenge', async () => {
    const status = { enabled: true, provider: 'turnstile', site_key: 'site' }
    const fetch = mockFetch(jsonResponse(status), jsonResponse(status))
    await expect(captchaApi.status()).resolves.toEqual(status)
    expect(callOf(fetch).init.method).toBe('GET')
    expect(callOf(fetch).url).toBe('/api/v1/auth/captcha')
    const controller = new AbortController()
    await captchaApi.status(controller.signal)
    expect(callOf(fetch, 1).init.signal).toBe(controller.signal)
  })

  it('goes out with each public form', async () => {
    const fetch = mockFetch(
      jsonResponse(makeSession()),
      jsonResponse(makeSession(), 201),
      new Response(null, { status: 202 })
    )
    await authApi.login({
      email: 'a@example.com',
      password: 'pw',
      captcha_token: 'one',
    })
    await signUpApi.signUp({
      name: 'A',
      email: 'a@example.com',
      password: 'pw',
      captcha_token: 'two',
    })
    await emailApi.forgot({ email: 'a@example.com', captcha_token: 'three' })
    expect(callOf(fetch, 0)).toMatchObject({
      url: '/api/v1/auth/login',
      body: { email: 'a@example.com', password: 'pw', captcha_token: 'one' },
    })
    expect(callOf(fetch, 1)).toMatchObject({
      url: '/api/v1/auth/sign-up',
      body: { captcha_token: 'two' },
    })
    expect(callOf(fetch, 2)).toMatchObject({
      url: '/api/v1/auth/password/forgot',
      body: { email: 'a@example.com', captcha_token: 'three' },
    })
  })
})

describe('captchaError', () => {
  it('reads what the server said about the challenge', () => {
    const refused = new ApiError(422, {
      errors: { captcha_token: 'Complete the challenge to continue.' },
    })
    expect(captchaError(refused)).toBe('Complete the challenge to continue.')
  })

  it('is nothing for any other failure', () => {
    const other = new ApiError(422, { errors: { email: 'Enter an email.' } })
    expect(captchaError(other)).toBeUndefined()
    expect(captchaError(new ApiError(401))).toBeUndefined()
    expect(captchaError(new Error('offline'))).toBeUndefined()
    expect(captchaError(undefined)).toBeUndefined()
  })
})
