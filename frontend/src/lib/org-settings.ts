import type { LinkDefaults, WorkspaceRole } from '@/api/types'

/** Longest expiry the server takes, in days. */
export const MAX_EXPIRY_DAYS = 3650

/** The roles an organization API token may have; never Owner. */
export const TOKEN_ROLES: readonly WorkspaceRole[] = [
  'admin',
  'member',
  'viewer',
]

/** The message under a days field that is neither empty nor a valid number. */
export const DAYS_PROBLEM = `Enter a whole number of days from 1 to ${MAX_EXPIRY_DAYS}.`

/**
 * Days typed into a field: `null` when left empty (no expiry), a whole number
 * from 1 to 3650, or `undefined` when it is neither.
 */
export function parseDays(text: string): number | null | undefined {
  const trimmed = text.trim()
  if (trimmed === '') return null
  if (!/^\d+$/.test(trimmed)) return undefined
  const days = Number(trimmed)
  return days >= 1 && days <= MAX_EXPIRY_DAYS ? days : undefined
}

/** The link defaults a form holds, as the server takes them. */
export function linkDefaultsInput(
  expiryDays: number | null,
  form: Pick<LinkDefaults, 'mobile_only' | 'members_custom_slugs'>
): LinkDefaults {
  return {
    expiry_days: expiryDays,
    mobile_only: form.mobile_only,
    members_custom_slugs: form.members_custom_slugs,
  }
}
