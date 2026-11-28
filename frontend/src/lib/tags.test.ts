import { describe, expect, it } from 'vitest'
import { TAG_MAX, TAGS_PER_LINK_MAX, addTag, checkTagName } from './tags'

describe('checkTagName', () => {
  it('accepts a trimmed name of 1 to 32 characters', () => {
    expect(checkTagName(' Promo 2026 ')).toBeNull()
    expect(checkTagName('é'.repeat(TAG_MAX))).toBeNull()
    expect(checkTagName('😀'.repeat(TAG_MAX))).toBeNull()
  })

  it('refuses an empty, long or control-character name', () => {
    for (const bad of ['', '   ', 'x'.repeat(TAG_MAX + 1), 'a\nb', 'a\u0007']) {
      expect(checkTagName(bad)).toMatch(/^Use 1 to 32 characters/)
    }
  })
})

describe('addTag', () => {
  it('adds a trimmed name', () => {
    expect(addTag(['news'], ' Promo ')).toEqual({
      tags: ['news', 'Promo'],
      error: null,
    })
  })

  it('keeps a name once, without regard to case', () => {
    expect(addTag(['Promo'], 'PROMO')).toEqual({ tags: ['Promo'], error: null })
  })

  it('refuses a bad name and keeps the tags', () => {
    const result = addTag(['a'], '')
    expect(result.tags).toEqual(['a'])
    expect(result.error).not.toBeNull()
  })

  it('refuses an eleventh tag', () => {
    const full = Array.from({ length: TAGS_PER_LINK_MAX }, (_, n) => `t${n}`)
    expect(addTag(full, 'more')).toEqual({
      tags: full,
      error: 'A link has at most 10 tags.',
    })
    expect(addTag(full, 'T0').error).toBeNull()
  })
})
