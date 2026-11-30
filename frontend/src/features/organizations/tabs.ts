/** The tabs of an organization's settings, in the order they show. */
export const ORGANIZATION_TABS = [
  'general',
  'members',
  'invitations',
  'activity',
  'danger',
] as const

export type OrganizationTab = (typeof ORGANIZATION_TABS)[number]
