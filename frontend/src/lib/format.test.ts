import { describe, expect, it } from 'vitest'
import { formatTimestamp } from './format'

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
