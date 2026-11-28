/** Mirrors crates/hywarp-links: the server checks again, and has the last word. */
export const TAG_MAX = 32
export const TAGS_PER_LINK_MAX = 10

/** A tag name as typed: trimmed, 1 to `TAG_MAX` characters, no control characters. */
export function checkTagName(input: string): string | null {
  const name = input.trim()
  const length = [...name].length
  // eslint-disable-next-line no-control-regex
  const control = /[\u0000-\u001f\u007f-\u009f]/
  if (length === 0 || length > TAG_MAX || control.test(name)) {
    return `Use 1 to ${TAG_MAX} characters, without control characters.`
  }
  return null
}

/** The result of adding a typed name to a link's tags. */
export type AddedTag = { tags: string[]; error: string | null }

/**
 * Adds `input` to `tags`: a name already there (without regard to case) is
 * kept once, and a name that is not valid or one too many is refused with a
 * message and the tags as they were.
 */
export function addTag(tags: string[], input: string): AddedTag {
  const error = checkTagName(input)
  if (error) return { tags, error }
  const name = input.trim()
  const key = name.toLowerCase()
  if (tags.some((tag) => tag.toLowerCase() === key)) {
    return { tags, error: null }
  }
  if (tags.length >= TAGS_PER_LINK_MAX) {
    return { tags, error: `A link has at most ${TAGS_PER_LINK_MAX} tags.` }
  }
  return { tags: [...tags, name], error: null }
}
