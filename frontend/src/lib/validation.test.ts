import { describe, expect, it } from 'vitest'
import { databaseServers } from './database-servers'
import {
  changePasswordSchema,
  createUserSchema,
  editUserSchema,
  linkSchema,
  PASSWORD_MAX,
  passwordSchema,
  profileSchema,
  setupAdminSchema,
  setupDatabaseSchema,
  setupServerSchema,
  signInSchema,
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

describe('linkSchema', () => {
  const valid = { target_url: ' https://example.com/a ', slug: '', title: '' }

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
