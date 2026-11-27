import { describe, expect, it } from 'vitest'
import { getCookie, removeCookie, setCookie } from './cookies'

describe('cookies', () => {
  it('sets, reads and removes a cookie', () => {
    expect(getCookie('theme')).toBeUndefined()
    setCookie('theme', 'dark')
    setCookie('other', 'x', 60)
    expect(getCookie('theme')).toBe('dark')
    expect(getCookie('other')).toBe('x')
    removeCookie('theme')
    expect(getCookie('theme')).toBeUndefined()
    expect(getCookie('other')).toBe('x')
  })
})
