import { describe, expect, it } from 'vitest'
import { databaseServers } from './database-servers'
import {
  blockHostSchema,
  changePasswordSchema,
  createUserSchema,
  editUserSchema,
  inviteSchema,
  linkSchema,
  organizationSchema,
  organizationSettingsSchema,
  PASSWORD_MAX,
  passwordSchema,
  profileSchema,
  setupAdminSchema,
  setupDatabaseSchema,
  setupServerSchema,
  signInSchema,
  signUpSchema,
  takedownSchema,
  toDatabaseInput,
  totpDisableSchema,
  totpFormSchema,
  unlockSchema,
} from './validation'

const firstMessage = (result: {
  success: boolean
  error?: { issues: { message: string }[] }
}) => result.error?.issues[0]?.message

describe('passwordSchema', () => {
  it('enforces 12 to 256 characters', () => {
    expect(passwordSchema.safeParse('a'.repeat(11)).success).toBe(false)
    expect(passwordSchema.safeParse('a'.repeat(12)).success).toBe(true)
    expect(passwordSchema.safeParse('a'.repeat(PASSWORD_MAX)).success).toBe(
      true
    )
    expect(passwordSchema.safeParse('a'.repeat(PASSWORD_MAX + 1)).success).toBe(
      false
    )
  })
})

describe('signInSchema and small forms', () => {
  it('validates sign-in', () => {
    expect(
      signInSchema.safeParse({ email: 'a@example.com', password: 'x' }).success
    ).toBe(true)
    expect(
      signInSchema.safeParse({ email: 'nope', password: '' }).success
    ).toBe(false)
  })

  it('validates TOTP codes', () => {
    expect(totpFormSchema.safeParse({ code: '123456' }).success).toBe(true)
    expect(totpFormSchema.safeParse({ code: '12345a' }).success).toBe(false)
    expect(totpFormSchema.safeParse({ code: '1234567' }).success).toBe(false)
  })

  it('validates the unlock secret, profile and TOTP disable', () => {
    expect(unlockSchema.safeParse({ secret: '  ' }).success).toBe(false)
    expect(unlockSchema.safeParse({ secret: 'abc' }).success).toBe(true)
    expect(profileSchema.parse({ name: '  Ada  ' })).toEqual({ name: 'Ada' })
    expect(profileSchema.safeParse({ name: 'x'.repeat(101) }).success).toBe(
      false
    )
    expect(totpDisableSchema.safeParse({ password: '' }).success).toBe(false)
  })
})

describe('setupServerSchema', () => {
  const valid = {
    public_url: 'https://app.example.com/',
    bind_host: '0.0.0.0',
    port: '8080',
    behind_proxy: false,
  }

  it('coerces the port and trims the trailing slash', () => {
    expect(setupServerSchema.parse(valid)).toEqual({
      public_url: 'https://app.example.com',
      bind_host: '0.0.0.0',
      port: 8080,
      behind_proxy: false,
    })
  })

  it('rejects bad URLs, hosts and ports', () => {
    expect(
      setupServerSchema.safeParse({ ...valid, public_url: 'ftp://x.example' })
        .success
    ).toBe(false)
    expect(
      setupServerSchema.safeParse({ ...valid, bind_host: ' ' }).success
    ).toBe(false)
    expect(
      firstMessage(setupServerSchema.safeParse({ ...valid, port: '0' }))
    ).toBe('Use a port between 1 and 65535.')
    expect(setupServerSchema.safeParse({ ...valid, port: 70000 }).success).toBe(
      false
    )
    expect(setupServerSchema.safeParse({ ...valid, port: 80.5 }).success).toBe(
      false
    )
    expect(setupServerSchema.safeParse({ ...valid, port: 'abc' }).success).toBe(
      false
    )
  })
})

describe('setupDatabaseSchema', () => {
  it('requires a postgres URL for postgres', () => {
    for (const url of ['postgres://u:p@h:5432/db', 'postgresql://h/db']) {
      expect(
        setupDatabaseSchema.safeParse({ kind: 'postgres', url, path: '' })
          .success
      ).toBe(true)
    }
    const bad = setupDatabaseSchema.safeParse({
      kind: 'postgres',
      url: 'mysql://h/db',
      path: 'x',
    })
    expect(bad.error?.issues[0]).toMatchObject({
      path: ['url'],
      message: 'Start with postgres:// or postgresql://',
    })
  })

  it('requires a path for sqlite', () => {
    expect(
      setupDatabaseSchema.safeParse({ kind: 'sqlite', url: '', path: 'a.db' })
        .success
    ).toBe(true)
    const bad = setupDatabaseSchema.safeParse({
      kind: 'sqlite',
      url: 'postgres://h/db',
      path: ' ',
    })
    expect(bad.error?.issues[0].path).toEqual(['path'])
    expect(
      setupDatabaseSchema.safeParse({ kind: 'oracle', url: '', path: 'a.db' })
        .success
    ).toBe(false)
  })

  it('builds the request body for the chosen kind', () => {
    const { kind } = databaseServers[0]
    expect(toDatabaseInput({ kind, url: 'x://h/db', path: 'x' })).toEqual({
      kind,
      url: 'x://h/db',
    })
    const sqlite = {
      kind: 'sqlite' as const,
      url: 'y',
      path: 'a.db',
    }
    expect(toDatabaseInput(sqlite)).toEqual({ kind: 'sqlite', path: 'a.db' })
  })
})

describe('password confirmation', () => {
  const pw = 'correct horse battery'

  it('checks the admin account confirmation', () => {
    const base = { name: 'Ada', email: 'a@example.com', password: pw }
    expect(
      setupAdminSchema.safeParse({ ...base, confirm_password: pw }).success
    ).toBe(true)
    const bad = setupAdminSchema.safeParse({
      ...base,
      confirm_password: 'other',
    })
    expect(bad.error?.issues[0]).toMatchObject({
      path: ['confirm_password'],
      message: 'The passwords do not match.',
    })
  })

  it('checks the change password confirmation', () => {
    const base = { current_password: 'old', new_password: pw }
    expect(
      changePasswordSchema.safeParse({ ...base, confirm_password: pw }).success
    ).toBe(true)
    expect(
      changePasswordSchema.safeParse({ ...base, confirm_password: 'x' }).error
        ?.issues[0].path
    ).toEqual(['confirm_password'])
  })
})

describe('user schemas', () => {
  it('validates create and edit', () => {
    expect(
      createUserSchema.safeParse({
        name: 'B',
        email: 'b@example.com',
        role: 'member',
        password: 'long-enough-pw',
      }).success
    ).toBe(true)
    expect(
      createUserSchema.safeParse({
        name: 'B',
        email: 'b@example.com',
        role: 'owner',
        password: 'long-enough-pw',
      }).success
    ).toBe(false)
    expect(
      editUserSchema.safeParse({ name: 'B', role: 'admin', disabled: true })
        .success
    ).toBe(true)
  })
})

describe('organization schemas', () => {
  const pw = 'correct horse battery'
  const account = {
    name: 'Ada',
    email: 'a@example.com',
    password: pw,
    confirm_password: pw,
  }

  it('takes a name and an optional slug', () => {
    expect(organizationSchema.parse({ name: ' Acme ', slug: '' })).toEqual({
      name: 'Acme',
      slug: '',
    })
    expect(organizationSchema.parse({ name: 'A', slug: ' Acme-1 ' }).slug).toBe(
      'Acme-1'
    )
    expect(
      firstMessage(organizationSchema.safeParse({ name: ' ', slug: '' }))
    ).toBe('Enter a name.')
    expect(
      firstMessage(
        organizationSchema.safeParse({ name: 'x'.repeat(101), slug: '' })
      )
    ).toBe('Use at most 100 characters.')
  })

  it('takes a description of up to 280 characters with the settings', () => {
    const settings = { name: 'Acme', slug: 'acme' }
    expect(
      organizationSettingsSchema.parse({ ...settings, description: ' Hi ' })
    ).toEqual({ ...settings, description: 'Hi' })
    expect(
      organizationSettingsSchema.safeParse({
        ...settings,
        description: 'x'.repeat(280),
      }).success
    ).toBe(true)
    expect(
      firstMessage(
        organizationSettingsSchema.safeParse({
          ...settings,
          description: 'x'.repeat(281),
        })
      )
    ).toBe('Use at most 280 characters.')
  })

  it('checks the slug rules', () => {
    for (const slug of ['ab', 'a'.repeat(41), '-abc', 'abc-', 'a_bc', 'a bc']) {
      expect(organizationSchema.safeParse({ name: 'A', slug }).success).toBe(
        false
      )
    }
    for (const slug of ['abc', 'a'.repeat(40), 'a-b-c', '1a2']) {
      expect(organizationSchema.safeParse({ name: 'A', slug }).success).toBe(
        true
      )
    }
  })

  it('validates sign-up with an optional organization', () => {
    const empty = { organization_name: '', organization_slug: '' }
    expect(signUpSchema.safeParse({ ...account, ...empty }).success).toBe(true)
    expect(
      signUpSchema.safeParse({
        ...account,
        organization_name: 'Acme',
        organization_slug: 'acme',
      }).success
    ).toBe(true)
    expect(
      signUpSchema.safeParse({ ...account, ...empty, confirm_password: 'x' })
        .error?.issues[0].path
    ).toEqual(['confirm_password'])
    expect(
      signUpSchema.safeParse({ ...account, ...empty, organization_slug: 'a' })
        .success
    ).toBe(false)
  })

  it('validates an invitation', () => {
    expect(
      inviteSchema.safeParse({ email: 'b@example.com', role: 'viewer' }).success
    ).toBe(true)
    expect(
      inviteSchema.safeParse({ email: 'b@example.com', role: 'boss' }).success
    ).toBe(false)
    expect(inviteSchema.safeParse({ email: 'b', role: 'member' }).success).toBe(
      false
    )
  })
})

describe('linkSchema', () => {
  const valid = {
    target_url: ' https://example.com/a ',
    slug: '',
    title: '',
    expires_at: '',
    disabled: false,
    mobile_only: false,
    tags: [],
  }

  it('takes an http or https target, trimmed', () => {
    const parsed = linkSchema.parse(valid)
    expect(parsed.target_url).toBe('https://example.com/a')
    expect(
      linkSchema.safeParse({ ...valid, target_url: 'HTTP://e.com' }).success
    ).toBe(true)
    for (const target of ['ftp://e.com', 'e.com', 'https://', '']) {
      expect(
        firstMessage(linkSchema.safeParse({ ...valid, target_url: target }))
      ).toBe('Enter an http or https URL.')
    }
    expect(
      firstMessage(
        linkSchema.safeParse({
          ...valid,
          target_url: `https://e.com/${'a'.repeat(2048)}`,
        })
      )
    ).toBe('Use at most 2048 characters.')
  })

  it('takes an optional slug and title', () => {
    expect(linkSchema.parse({ ...valid, slug: ' go_2-a ' }).slug).toBe('go_2-a')
    expect(firstMessage(linkSchema.safeParse({ ...valid, slug: 'a b' }))).toBe(
      'Use letters, digits, dashes or underscores.'
    )
    expect(
      firstMessage(linkSchema.safeParse({ ...valid, slug: 'a'.repeat(65) }))
    ).toBe('Use at most 64 characters.')
    expect(
      firstMessage(linkSchema.safeParse({ ...valid, title: 't'.repeat(201) }))
    ).toBe('Use at most 200 characters.')
  })
})

describe('blockHostSchema', () => {
  it('takes a host name, lower-cased, and an optional reason', () => {
    expect(
      blockHostSchema.parse({ pattern: ' Evil.Example ', reason: ' spam ' })
    ).toEqual({ pattern: 'evil.example', reason: 'spam' })
    expect(blockHostSchema.parse({ pattern: 'zip', reason: '' }).pattern).toBe(
      'zip'
    )
    for (const pattern of ['', 'https://e.com', 'e.com/x', 'a b', 'a..b']) {
      expect(
        firstMessage(blockHostSchema.safeParse({ pattern, reason: '' }))
      ).toBe(
        'Enter a host name such as example.com, without https:// or a path.'
      )
    }
    expect(
      firstMessage(
        blockHostSchema.safeParse({ pattern: 'a'.repeat(254), reason: '' })
      )
    ).toBe('Use at most 253 characters.')
    expect(
      firstMessage(
        blockHostSchema.safeParse({ pattern: 'e.com', reason: 'r'.repeat(501) })
      )
    ).toBe('Use at most 500 characters.')
  })
})

describe('takedownSchema', () => {
  it('takes a slug and a reason', () => {
    expect(
      takedownSchema.parse({ slug: ' go ', reason: ' phishing ' })
    ).toEqual({ slug: 'go', reason: 'phishing' })
    expect(
      firstMessage(takedownSchema.safeParse({ slug: 'a/b', reason: 'r' }))
    ).toBe('Enter the slug: letters, digits, dashes or underscores.')
    expect(
      firstMessage(
        takedownSchema.safeParse({ slug: 'a'.repeat(65), reason: 'r' })
      )
    ).toBe('Use at most 64 characters.')
    expect(
      firstMessage(takedownSchema.safeParse({ slug: 'go', reason: ' ' }))
    ).toBe("Say why, for the link's owners.")
    expect(
      firstMessage(
        takedownSchema.safeParse({ slug: 'go', reason: 'r'.repeat(501) })
      )
    ).toBe('Use at most 500 characters.')
  })
})
