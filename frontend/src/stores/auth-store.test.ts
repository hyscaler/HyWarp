import { makeSession, makeUser } from '@/test/helpers'
import { describe, expect, it } from 'vitest'
import { isAdmin, useAuthStore } from './auth-store'

describe('useAuthStore', () => {
  it('starts empty', () => {
    expect(useAuthStore.getState()).toMatchObject({
      user: null,
      csrfToken: null,
    })
  })

  it('stores a session, a user and a token, then resets', () => {
    const store = useAuthStore.getState()
    const session = makeSession()
    store.setSession(session)
    expect(useAuthStore.getState().user).toEqual(session.user)
    expect(useAuthStore.getState().csrfToken).toBe('csrf-1')

    const renamed = makeUser({ name: 'Renamed' })
    useAuthStore.getState().setUser(renamed)
    expect(useAuthStore.getState().user).toEqual(renamed)
    expect(useAuthStore.getState().csrfToken).toBe('csrf-1')

    useAuthStore.getState().setCsrfToken('csrf-2')
    expect(useAuthStore.getState().csrfToken).toBe('csrf-2')

    useAuthStore.getState().reset()
    expect(useAuthStore.getState()).toMatchObject({
      user: null,
      csrfToken: null,
    })
  })

  it('never writes to browser storage', () => {
    useAuthStore.getState().setSession(makeSession())
    expect(localStorage.length).toBe(0)
    expect(sessionStorage.length).toBe(0)
    expect(document.cookie).toBe('')
  })
})

describe('isAdmin', () => {
  it('is true for admins only', () => {
    expect(isAdmin(makeUser({ role: 'admin' }))).toBe(true)
    expect(isAdmin(makeUser({ role: 'member' }))).toBe(false)
    expect(isAdmin(null)).toBe(false)
    expect(isAdmin(undefined)).toBe(false)
  })
})
