import { describe, expect, it } from 'vitest'
import { cn, getDisplayNameInitials } from './utils'

describe('cn', () => {
  it('merges and dedupes Tailwind classes', () => {
    const hidden = false
    expect(cn('px-2', 'px-4', hidden && 'hidden', 'text-sm')).toBe(
      'px-4 text-sm'
    )
  })
})

describe('getDisplayNameInitials', () => {
  it('handles empty, one-word and multi-word names', () => {
    expect(getDisplayNameInitials('   ')).toBe('?')
    expect(getDisplayNameInitials('ada')).toBe('AD')
    expect(getDisplayNameInitials('Ada  King Lovelace')).toBe('AL')
  })
})
