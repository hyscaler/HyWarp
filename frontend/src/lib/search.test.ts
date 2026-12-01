import { describe, expect, it } from 'vitest'
import { matchesQuery } from './search'

describe('matchesQuery', () => {
  it('matches everything without a query', () => {
    expect(matchesQuery('', 'a')).toBe(true)
    expect(matchesQuery('   ')).toBe(true)
  })

  it('looks in every field without regard to case', () => {
    expect(matchesQuery(' Spam ', 'evil.example', 'Sends SPAM')).toBe(true)
    expect(matchesQuery('ada', null, undefined, 'ADA@example.com')).toBe(true)
    expect(matchesQuery('bob', 'ada@example.com', null)).toBe(false)
  })
})
