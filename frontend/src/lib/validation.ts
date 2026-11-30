import { z } from 'zod'
import type { SetupDatabaseInput } from '@/api/types'
import { databaseServers } from './database-servers'

export const PASSWORD_MIN = 12
export const PASSWORD_MAX = 256

export const passwordSchema = z
  .string()
  .min(PASSWORD_MIN, `Use at least ${PASSWORD_MIN} characters.`)
  .max(PASSWORD_MAX, `Use at most ${PASSWORD_MAX} characters.`)

export const emailSchema = z.email('Enter a valid email address.')

export const nameSchema = z
  .string()
  .trim()
  .min(1, 'Enter a name.')
  .max(100, 'Use at most 100 characters.')

export const totpCodeSchema = z
  .string()
  .regex(/^\d{6}$/, 'Enter the 6-digit code.')

export const roleSchema = z.enum(['admin', 'member'])

export const signInSchema = z.object({
  email: emailSchema,
  password: z.string().min(1, 'Enter your password.'),
})

export const totpFormSchema = z.object({ code: totpCodeSchema })

export const unlockSchema = z.object({
  secret: z.string().trim().min(1, 'Enter the access secret.'),
})

export const setupServerSchema = z.object({
  public_url: z
    .url({ protocol: /^https?$/, error: 'Enter an http or https URL.' })
    .transform((url) => url.replace(/\/+$/, '')),
  bind_host: z.string().trim().min(1, 'Enter the address to listen on.'),
  port: z.coerce
    .number<string | number>('Enter a port number.')
    .int('Enter a whole number.')
    .min(1, 'Use a port between 1 and 65535.')
    .max(65535, 'Use a port between 1 and 65535.'),
  behind_proxy: z.boolean(),
})

export const setupDatabaseSchema = z
  .object({
    kind: z.enum(['sqlite', 'postgres']),
    url: z.string().trim(),
    path: z.string().trim(),
  })
  .superRefine((v, ctx) => {
    const server = databaseServers.find((s) => s.kind === v.kind)
    if (server && !server.pattern.test(v.url)) {
      ctx.addIssue({
        code: 'custom',
        path: ['url'],
        message: `Start with ${server.start}`,
      })
    }
    if (v.kind === 'sqlite' && v.path.length === 0) {
      ctx.addIssue({
        code: 'custom',
        path: ['path'],
        message: 'Enter a file path.',
      })
    }
  })

/** The request body for the chosen kind, without the unused field. */
export function toDatabaseInput(
  values: z.infer<typeof setupDatabaseSchema>
): SetupDatabaseInput {
  return values.kind === 'sqlite'
    ? { kind: 'sqlite', path: values.path }
    : { kind: values.kind, url: values.url }
}

const accountFields = {
  name: nameSchema,
  email: emailSchema,
  password: passwordSchema,
  confirm_password: z.string(),
}

const passwordsMatch = (v: { password: string; confirm_password: string }) =>
  v.password === v.confirm_password

const passwordsDiffer = {
  path: ['confirm_password'],
  message: 'The passwords do not match.',
}

export const setupAdminSchema = z
  .object(accountFields)
  .refine(passwordsMatch, passwordsDiffer)

/** Mirrors the organization rules of docs/API.md: the server has the last word. */
export const ORGANIZATION_NAME_MAX = 100
export const ORGANIZATION_SLUG_MIN = 3
export const ORGANIZATION_SLUG_MAX = 40

/** An optional slug: empty, or an address the server accepts once lower-cased. */
const organizationSlugSchema = z
  .string()
  .trim()
  .refine(
    (slug) =>
      slug === '' ||
      (slug.length >= ORGANIZATION_SLUG_MIN &&
        slug.length <= ORGANIZATION_SLUG_MAX &&
        /^[A-Za-z0-9]([A-Za-z0-9-]*[A-Za-z0-9])?$/.test(slug)),
    `Use ${ORGANIZATION_SLUG_MIN} to ${ORGANIZATION_SLUG_MAX} letters, digits or dashes, not starting or ending with a dash.`
  )

const organizationNameSchema = z
  .string()
  .trim()
  .max(
    ORGANIZATION_NAME_MAX,
    `Use at most ${ORGANIZATION_NAME_MAX} characters.`
  )

export const organizationSchema = z.object({
  name: organizationNameSchema.min(1, 'Enter a name.'),
  slug: organizationSlugSchema,
})

export const ORGANIZATION_DESCRIPTION_MAX = 280

/** An organization's settings: its name, address and what it says about itself. */
export const organizationSettingsSchema = organizationSchema.extend({
  description: z
    .string()
    .trim()
    .max(
      ORGANIZATION_DESCRIPTION_MAX,
      `Use at most ${ORGANIZATION_DESCRIPTION_MAX} characters.`
    ),
})

/** The sign-up form: an account, and optionally an organization to own. */
export const signUpSchema = z
  .object({
    ...accountFields,
    organization_name: organizationNameSchema,
    organization_slug: organizationSlugSchema,
  })
  .refine(passwordsMatch, passwordsDiffer)

export const inviteSchema = z.object({
  email: emailSchema,
  role: z.enum(['owner', 'admin', 'member', 'viewer']),
})

export const profileSchema = z.object({ name: nameSchema })

export const changePasswordSchema = z
  .object({
    current_password: z.string().min(1, 'Enter your current password.'),
    new_password: passwordSchema,
    confirm_password: z.string(),
  })
  .refine((v) => v.new_password === v.confirm_password, {
    path: ['confirm_password'],
    message: 'The passwords do not match.',
  })

export const totpDisableSchema = z.object({
  password: z.string().min(1, 'Enter your password.'),
})

export const createUserSchema = z.object({
  name: nameSchema,
  email: emailSchema,
  role: roleSchema,
  password: passwordSchema,
})

export const editUserSchema = z.object({
  name: nameSchema,
  role: roleSchema,
  disabled: z.boolean(),
})

/** Mirrors crates/hywarp-links: the server checks again, and has the last word. */
export const SLUG_MAX = 64
export const TITLE_MAX = 200

export const linkSchema = z.object({
  target_url: z
    .string()
    .trim()
    .regex(/^https?:\/\/[^\s/?#]+/i, 'Enter an http or https URL.')
    .max(2048, 'Use at most 2048 characters.'),
  slug: z
    .string()
    .trim()
    .regex(/^[A-Za-z0-9_-]*$/, 'Use letters, digits, dashes or underscores.')
    .max(SLUG_MAX, `Use at most ${SLUG_MAX} characters.`),
  title: z
    .string()
    .trim()
    .max(TITLE_MAX, `Use at most ${TITLE_MAX} characters.`),
  /** A `datetime-local` value, or empty for never. */
  expires_at: z.string(),
  disabled: z.boolean(),
  mobile_only: z.boolean(),
  /** Checked as each is added (lib/tags.ts). */
  tags: z.array(z.string()),
})

/** Mirrors crates/hywarp-links and the abuse routes (ADR 0016). */
export const REASON_MAX = 500

export const blockHostSchema = z.object({
  pattern: z
    .string()
    .trim()
    .toLowerCase()
    .regex(
      /^[a-z0-9-]+(\.[a-z0-9-]+)*\.?$/,
      'Enter a host name such as example.com, without https:// or a path.'
    )
    .max(253, 'Use at most 253 characters.'),
  reason: z
    .string()
    .trim()
    .max(REASON_MAX, `Use at most ${REASON_MAX} characters.`),
})

export const takedownSchema = z.object({
  slug: z
    .string()
    .trim()
    .regex(
      /^[A-Za-z0-9_-]+$/,
      'Enter the slug: letters, digits, dashes or underscores.'
    )
    .max(SLUG_MAX, `Use at most ${SLUG_MAX} characters.`),
  reason: z
    .string()
    .trim()
    .min(1, "Say why, for the link's owners.")
    .max(REASON_MAX, `Use at most ${REASON_MAX} characters.`),
})

export type SignInValues = z.infer<typeof signInSchema>
export type SetupServerValues = z.input<typeof setupServerSchema>
export type SetupDatabaseValues = z.infer<typeof setupDatabaseSchema>
export type SetupAdminValues = z.infer<typeof setupAdminSchema>
export type ChangePasswordValues = z.infer<typeof changePasswordSchema>
export type CreateUserValues = z.infer<typeof createUserSchema>
export type EditUserValues = z.infer<typeof editUserSchema>
export type OrganizationValues = z.infer<typeof organizationSchema>
export type OrganizationSettingsValues = z.infer<
  typeof organizationSettingsSchema
>
export type SignUpValues = z.infer<typeof signUpSchema>
export type InviteValues = z.infer<typeof inviteSchema>
export type LinkValues = z.infer<typeof linkSchema>
export type BlockHostValues = z.infer<typeof blockHostSchema>
export type TakedownValues = z.infer<typeof takedownSchema>
