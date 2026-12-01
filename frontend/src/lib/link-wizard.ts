import type {
  CreateLinkInput,
  LinkDefaults,
  ShortLink,
  UpdateLinkInput,
  Workspace,
} from '@/api/types'
import { formatTimestamp, fromLocalInput, toLocalInput } from './format'
import type { LinkValues } from './validation'

/** The steps of creating or editing a link, in order. */
export const WIZARD_STEPS = [1, 2, 3] as const

export type WizardStep = (typeof WIZARD_STEPS)[number]

export const LAST_STEP: WizardStep = 3

export const STEP_TITLES: Record<WizardStep, string> = {
  1: 'Destination',
  2: 'Options',
  3: 'Review',
}

/** The fields each step asks for, and checks before the next one opens. */
export const STEP_FIELDS: Record<WizardStep, readonly (keyof LinkValues)[]> = {
  1: ['target_url', 'slug'],
  2: ['title', 'tags', 'expires_at', 'mobile_only', 'disabled'],
  3: [],
}

/** Every field, in the order the steps ask for them. */
export const LINK_FIELDS: readonly (keyof LinkValues)[] = WIZARD_STEPS.flatMap(
  (step) => STEP_FIELDS[step]
)

/** What a field is called on the page. */
export const FIELD_LABELS: Record<keyof LinkValues, string> = {
  target_url: 'Destination',
  slug: 'Slug',
  title: 'Title',
  tags: 'Tags',
  expires_at: 'Expires',
  mobile_only: 'Mobile only',
  disabled: 'Disabled',
}

/**
 * The organization defaults a new link starts from: `null` when editing a
 * link (it keeps what it has) and in a personal workspace.
 */
export function workspaceDefaults(
  workspace: Pick<Workspace, 'link_defaults'>,
  link?: ShortLink
): LinkDefaults | null {
  return link ? null : workspace.link_defaults
}

/** Where a new link's expiry and mobile-only fields came from. */
export function defaultsNote(workspace: Pick<Workspace, 'name'>): string {
  return `Starts from ${workspace.name}'s link defaults.`
}

/** Why the slug cannot be chosen, or `null` when it can: a Member where only admins and owners choose. */
export function slugLockReason(
  workspace: Pick<Workspace, 'link_defaults' | 'role'>
): string | null {
  return workspace.link_defaults?.members_custom_slugs === false &&
    workspace.role === 'member'
    ? 'Your organization lets only admins and owners choose slugs, so a new link gets a generated one.'
    : null
}

/**
 * What the form starts with: an empty link, or `link` as it is. A new link
 * in an organization starts from its `defaults`, with the expiry counted from
 * `now` (Unix seconds).
 */
export function linkDefaults(
  link?: ShortLink,
  defaults: LinkDefaults | null = null,
  now: number = Date.now() / 1000
): LinkValues {
  const expiry =
    defaults?.expiry_days == null ? null : now + defaults.expiry_days * 86_400
  return {
    target_url: link?.target_url ?? '',
    slug: link?.slug ?? '',
    title: link?.title ?? '',
    expires_at: toLocalInput(link ? link.expires_at : expiry),
    disabled: link?.disabled ?? false,
    mobile_only: link?.mobile_only ?? defaults?.mobile_only ?? false,
    tags: link?.tags ?? [],
  }
}

/**
 * The step to show: the one the address asks for, but never past `reached`,
 * the furthest step whose earlier steps passed their checks. A reload or a
 * pasted address starts over at the first step rather than at a review of
 * nothing.
 */
export function clampStep(
  asked: number | undefined,
  reached: WizardStep
): WizardStep {
  const step = WIZARD_STEPS.find((known) => known === asked) ?? 1
  return step > reached ? reached : step
}

/** The first step that asks for one of `fields`; `null` when none does. */
export function stepOfFields(fields: readonly string[]): WizardStep | null {
  return (
    WIZARD_STEPS.find((step) =>
      STEP_FIELDS[step].some((field) => fields.includes(field))
    ) ?? null
  )
}

/**
 * What is wrong with an expiry before the server is asked: one that was
 * changed must be in the future at `now` (Unix seconds, the present when
 * left out). An expiry left as the link has it is fine, so an expired link
 * can still be edited.
 */
export function expiryProblem(
  value: string,
  link: ShortLink | undefined,
  now: number = Date.now() / 1000
): string | null {
  if (!value || (link && value === toLocalInput(link.expires_at))) return null
  const at = fromLocalInput(value)
  if (at === null) return 'Enter a date and time.'
  return at > now ? null : 'Choose a time in the future.'
}

/**
 * The request that creates a link: only what was filled in. With `defaults`
 * in play the server fills what is left out, so an expiry the user cleared is
 * sent as `null` and a switch turned off as `false`.
 */
export function createInput(
  values: LinkValues,
  defaults: LinkDefaults | null = null
): CreateLinkInput {
  const neverExpires = defaults?.expiry_days != null && !values.expires_at
  return {
    target_url: values.target_url,
    ...(values.slug && { slug: values.slug }),
    ...(values.title && { title: values.title }),
    ...(values.expires_at && { expires_at: fromLocalInput(values.expires_at) }),
    ...(neverExpires && { expires_at: null }),
    ...(values.disabled && { disabled: true }),
    ...((values.mobile_only || defaults?.mobile_only) && {
      mobile_only: values.mobile_only,
    }),
    ...(values.tags.length > 0 && { tags: values.tags }),
  }
}

/**
 * The request that saves `link`. The picker has minutes only: an expiry left
 * alone is not sent, so an expired link can still be edited. A slug the user
 * may not choose (`lockSlug`) is not sent either.
 */
export function updateInput(
  link: ShortLink,
  values: LinkValues,
  lockSlug = false
): UpdateLinkInput {
  const expiry =
    values.expires_at === toLocalInput(link.expires_at)
      ? {}
      : { expires_at: fromLocalInput(values.expires_at) }
  return {
    target_url: values.target_url,
    ...(!lockSlug && { slug: values.slug }),
    title: values.title,
    disabled: values.disabled,
    mobile_only: values.mobile_only,
    tags: values.tags,
    ...expiry,
  }
}

/**
 * Where the previewed short link starts: the base the server answered,
 * else the edited link's short URL without its slug; `null` while neither
 * is known.
 */
export function previewBase(
  linkBase: string | undefined,
  link?: Pick<ShortLink, 'short_url' | 'slug'>
): string | null {
  if (linkBase) return linkBase
  if (link && link.short_url.endsWith(`/${link.slug}`)) {
    return link.short_url.slice(0, -(link.slug.length + 1))
  }
  return null
}

/** The host of a destination as typed so far; `null` until it reads as an address. */
export function destinationHost(target: string): string | null {
  try {
    const url = new URL(target.trim())
    return url.protocol === 'http:' || url.protocol === 'https:'
      ? url.host
      : null
  } catch {
    return null
  }
}

/** A workspace as the page names it. */
export function workspaceLabel(
  workspace: Pick<Workspace, 'kind' | 'name'>
): string {
  return workspace.kind === 'personal' ? 'Personal' : workspace.name
}

/** A row of the review: a label, its value, and the step that changes it. */
export type ReviewRow = { label: string; value: string; step: WizardStep }

/** What the review step lists before the link is created or saved. */
export function reviewRows(
  values: LinkValues,
  workspace: string,
  locale?: string
): ReviewRow[] {
  return [
    { label: 'Workspace', value: workspace, step: 1 },
    { label: FIELD_LABELS.target_url, value: values.target_url, step: 1 },
    {
      label: FIELD_LABELS.slug,
      value: values.slug || 'Generated when the link is created',
      step: 1,
    },
    { label: FIELD_LABELS.title, value: values.title || 'None', step: 2 },
    {
      label: FIELD_LABELS.tags,
      value: values.tags.join(', ') || 'None',
      step: 2,
    },
    {
      label: FIELD_LABELS.expires_at,
      value: values.expires_at
        ? formatTimestamp(fromLocalInput(values.expires_at), locale)
        : 'Never',
      step: 2,
    },
    {
      label: FIELD_LABELS.mobile_only,
      value: values.mobile_only
        ? 'Yes. Other devices see a QR code instead of the destination.'
        : 'No. Every device is redirected.',
      step: 2,
    },
    {
      label: FIELD_LABELS.disabled,
      value: values.disabled
        ? 'Yes. It answers 410 Gone until it is enabled.'
        : 'No',
      step: 2,
    },
  ]
}
