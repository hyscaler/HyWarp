import type {
  CreateLinkInput,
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

/** What the form starts with: an empty link, or `link` as it is. */
export function linkDefaults(link?: ShortLink): LinkValues {
  return {
    target_url: link?.target_url ?? '',
    slug: link?.slug ?? '',
    title: link?.title ?? '',
    expires_at: toLocalInput(link?.expires_at),
    disabled: link?.disabled ?? false,
    mobile_only: link?.mobile_only ?? false,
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

/** The request that creates a link: only what was filled in. */
export function createInput(values: LinkValues): CreateLinkInput {
  return {
    target_url: values.target_url,
    ...(values.slug && { slug: values.slug }),
    ...(values.title && { title: values.title }),
    ...(values.expires_at && { expires_at: fromLocalInput(values.expires_at) }),
    ...(values.disabled && { disabled: true }),
    ...(values.mobile_only && { mobile_only: true }),
    ...(values.tags.length > 0 && { tags: values.tags }),
  }
}

/**
 * The request that saves `link`. The picker has minutes only: an expiry left
 * alone is not sent, so an expired link can still be edited.
 */
export function updateInput(
  link: ShortLink,
  values: LinkValues
): UpdateLinkInput {
  const expiry =
    values.expires_at === toLocalInput(link.expires_at)
      ? {}
      : { expires_at: fromLocalInput(values.expires_at) }
  return {
    target_url: values.target_url,
    slug: values.slug,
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
