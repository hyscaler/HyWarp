import { describe, expect, it } from 'vitest'
import { linkDefaultsInput, parseDays } from './org-settings'

describe('parseDays', () => {
  it('reads empty as no expiry and whole days in range as a number', () => {
    expect(parseDays('')).toBeNull()
    expect(parseDays('  ')).toBeNull()
    expect(parseDays('1')).toBe(1)
    expect(parseDays(' 30 ')).toBe(30)
    expect(parseDays('3650')).toBe(3650)
  })

  it('refuses anything else', () => {
    for (const text of ['0', '3651', '-1', '1.5', 'ten', '1e3']) {
      expect(parseDays(text)).toBeUndefined()
    }
  })
})

describe('linkDefaultsInput', () => {
  it('puts the days and the switches in the request', () => {
    expect(
      linkDefaultsInput(7, { mobile_only: true, members_custom_slugs: false })
    ).toEqual({
      expiry_days: 7,
      mobile_only: true,
      members_custom_slugs: false,
    })
  })
})
