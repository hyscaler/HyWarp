import { describe, expect, it } from 'vitest'
import {
  formatTimestamp,
  fromLocalInput,
  previewUrl,
  relativeTime,
  toLocalInput,
} from './format'

describe('previewUrl', () => {
  it('adds a plus to the short URL', () => {
    expect(previewUrl('https://s.example/go')).toBe('https://s.example/go+')
  })
})

describe('formatTimestamp', () => {
  it('reads null and undefined as Never', () => {
    expect(formatTimestamp(null)).toBe('Never')
    expect(formatTimestamp(undefined)).toBe('Never')
  })

  it('formats Unix seconds', () => {
    const text = formatTimestamp(1_700_000_000, 'en-US')
    expect(text).toContain('2023')
    expect(text).toContain('Nov')
  })
})

describe('datetime-local values', () => {
  it('reads null and undefined as empty', () => {
    expect(toLocalInput(null)).toBe('')
    expect(toLocalInput(undefined)).toBe('')
  })

  it('round trips to the minute, in local time', () => {
    const seconds = Math.floor(new Date(2026, 10, 28, 9, 5, 0).getTime() / 1000)
    expect(toLocalInput(seconds)).toBe('2026-11-28T09:05')
    expect(fromLocalInput('2026-11-28T09:05')).toBe(seconds)
    // Seconds are dropped going out.
    expect(toLocalInput(seconds + 42)).toBe('2026-11-28T09:05')
  })

  it('reads an empty or invalid value as no time', () => {
    expect(fromLocalInput('')).toBeNull()
    expect(fromLocalInput('not a date')).toBeNull()
  })
})

describe('relativeTime', () => {
  const now = 1_700_000_000
  it('reads null and undefined as Never', () => {
    expect(relativeTime(null, now)).toBe('Never')
    expect(relativeTime(undefined, now)).toBe('Never')
  })

  it('tells the largest whole unit, past and future', () => {
    expect(relativeTime(now - 20, now, 'en')).toBe('now')
    expect(relativeTime(now - 60, now, 'en')).toBe('1 minute ago')
    expect(relativeTime(now - 3 * 3_600 - 5, now, 'en')).toBe('3 hours ago')
    expect(relativeTime(now - 86_400, now, 'en')).toBe('yesterday')
    expect(relativeTime(now + 2 * 86_400, now, 'en')).toBe('in 2 days')
    expect(relativeTime(now - 14 * 86_400, now, 'en')).toBe('2 weeks ago')
    expect(relativeTime(now - 65 * 86_400, now, 'en')).toBe('2 months ago')
    expect(relativeTime(now + 400 * 86_400, now, 'en')).toBe('next year')
  })
})
