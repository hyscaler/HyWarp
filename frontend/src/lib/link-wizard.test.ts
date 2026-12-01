import { describe, expect, it } from 'vitest'
import type { ShortLink } from '@/api/types'
import { toLocalInput } from './format'
import {
  clampStep,
  createInput,
  defaultsNote,
  destinationHost,
  expiryProblem,
  FIELD_LABELS,
  LINK_FIELDS,
  linkDefaults,
  previewBase,
  reviewRows,
  slugLockReason,
  STEP_FIELDS,
  stepOfFields,
  updateInput,
  WIZARD_STEPS,
  workspaceDefaults,
  workspaceLabel,
} from './link-wizard'
import { linkSchema, type LinkValues } from './validation'

const NOW = 1_700_000_000

const link: ShortLink = {
  id: 7,
  workspace_id: 4,
  slug: 'go',
  short_url: 'https://hyw.example/go',
  target_url: 'https://example.com/a',
  title: 'Launch',
  created_at: 1,
  updated_at: 2,
  created_by: 1,
  updated_by: 1,
  deleted_at: null,
  deleted_by: null,
  expires_at: NOW - 3600,
  disabled: true,
  mobile_only: true,
  status: 'disabled',
  clicks: 0,
  tags: ['Promo'],
  takedown: null,
}

const empty: LinkValues = {
  target_url: 'https://example.com/a',
  slug: '',
  title: '',
  expires_at: '',
  disabled: false,
  mobile_only: false,
  tags: [],
}

describe('the steps', () => {
  it('ask for every field of the form once', () => {
    const fields = Object.keys(linkSchema.shape).sort()
    expect([...LINK_FIELDS].sort()).toEqual(fields)
    expect(new Set(LINK_FIELDS).size).toBe(LINK_FIELDS.length)
    expect(Object.keys(FIELD_LABELS).sort()).toEqual(fields)
    expect(STEP_FIELDS[3]).toEqual([])
  })

  it('show the step asked for, up to the furthest one reached', () => {
    expect(clampStep(undefined, 3)).toBe(1)
    expect(clampStep(1, 1)).toBe(1)
    expect(clampStep(2, 1)).toBe(1)
    expect(clampStep(3, 2)).toBe(2)
    expect(clampStep(2, 2)).toBe(2)
    expect(clampStep(3, 3)).toBe(3)
    expect(clampStep(2, 3)).toBe(2)
    for (const odd of [0, 4, -1, 1.5, Number.NaN]) {
      expect(clampStep(odd, 3)).toBe(1)
    }
  })

  it('find the step a field is on', () => {
    expect(stepOfFields(['slug'])).toBe(1)
    expect(stepOfFields(['target_url'])).toBe(1)
    for (const field of STEP_FIELDS[2]) {
      expect(stepOfFields([field])).toBe(2)
    }
    // The earliest step wins, whatever the order.
    expect(stepOfFields(['expires_at', 'slug'])).toBe(1)
    expect(stepOfFields(['workspace', 'tags'])).toBe(2)
    expect(stepOfFields(['workspace'])).toBeNull()
    expect(stepOfFields([])).toBeNull()
    expect(WIZARD_STEPS).toEqual([1, 2, 3])
  })
})

describe('linkDefaults', () => {
  it('start empty for a new link', () => {
    expect(linkDefaults()).toEqual({ ...empty, target_url: '' })
  })

  it('start from the link when editing', () => {
    expect(linkDefaults(link)).toEqual({
      target_url: 'https://example.com/a',
      slug: 'go',
      title: 'Launch',
      expires_at: toLocalInput(NOW - 3600),
      disabled: true,
      mobile_only: true,
      tags: ['Promo'],
    })
    expect(linkDefaults({ ...link, expires_at: null }).expires_at).toBe('')
  })
})

describe('organization link defaults', () => {
  const defaults = {
    expiry_days: 7,
    mobile_only: true,
    members_custom_slugs: false,
  }
  const never = { ...defaults, expiry_days: null, mobile_only: false }

  it('apply to a new link only', () => {
    expect(workspaceDefaults({ link_defaults: defaults })).toBe(defaults)
    expect(workspaceDefaults({ link_defaults: defaults }, link)).toBeNull()
    expect(workspaceDefaults({ link_defaults: null })).toBeNull()
  })

  it('give a new link its expiry and mobile-only setting', () => {
    expect(linkDefaults(undefined, defaults, NOW)).toEqual({
      ...empty,
      target_url: '',
      expires_at: toLocalInput(NOW + 7 * 86_400),
      mobile_only: true,
    })
    expect(linkDefaults(undefined, never, NOW)).toEqual({
      ...empty,
      target_url: '',
    })
    expect(linkDefaults(undefined, null, NOW).expires_at).toBe('')
  })

  it('leave an edited link as it is', () => {
    expect(linkDefaults(link, defaults, NOW)).toEqual(linkDefaults(link))
  })

  it('send what the user cleared, so the server does not fill it back in', () => {
    expect(createInput(empty, defaults)).toEqual({
      target_url: 'https://example.com/a',
      expires_at: null,
      mobile_only: false,
    })
    expect(createInput({ ...empty, mobile_only: true }, defaults)).toEqual({
      target_url: 'https://example.com/a',
      expires_at: null,
      mobile_only: true,
    })
    expect(createInput(empty, never)).toEqual({
      target_url: 'https://example.com/a',
    })
    const kept = createInput(
      { ...empty, expires_at: toLocalInput(NOW + 3600) },
      defaults
    )
    expect(kept.expires_at).toBe(Math.floor((NOW + 3600) / 60) * 60)
  })

  it('name where the fields came from', () => {
    expect(defaultsNote({ name: 'Acme' })).toBe(
      "Starts from Acme's link defaults."
    )
  })

  it('lock the slug for a Member when only admins and owners choose', () => {
    const locked = { link_defaults: defaults, role: 'member' as const }
    expect(slugLockReason(locked)).toContain('only admins and owners')
    expect(slugLockReason({ ...locked, role: 'admin' })).toBeNull()
    expect(slugLockReason({ ...locked, role: 'viewer' })).toBeNull()
    expect(
      slugLockReason({
        ...locked,
        link_defaults: { ...defaults, members_custom_slugs: true },
      })
    ).toBeNull()
    expect(slugLockReason({ link_defaults: null, role: 'member' })).toBeNull()
  })

  it('leave the slug out of a save when it is locked', () => {
    expect(updateInput(link, linkDefaults(link), true)).not.toHaveProperty(
      'slug'
    )
    expect(updateInput(link, linkDefaults(link))).toHaveProperty('slug', 'go')
  })
})

describe('expiryProblem', () => {
  it('takes no expiry, and a future one', () => {
    expect(expiryProblem('', undefined, NOW)).toBeNull()
    expect(expiryProblem('', link, NOW)).toBeNull()
    expect(expiryProblem(toLocalInput(NOW + 120), undefined, NOW)).toBeNull()
    expect(expiryProblem(toLocalInput(NOW + 120), link, NOW)).toBeNull()
  })

  it('refuses a time that is not in the future', () => {
    const past = toLocalInput(NOW - 120)
    expect(expiryProblem(past, undefined, NOW)).toBe(
      'Choose a time in the future.'
    )
    expect(expiryProblem(past, link, NOW)).toBe('Choose a time in the future.')
    // The second it names is too late already.
    const minute = Math.floor(NOW / 60) * 60
    expect(expiryProblem(toLocalInput(minute), undefined, minute)).toBe(
      'Choose a time in the future.'
    )
    expect(
      expiryProblem(toLocalInput(minute), undefined, minute - 1)
    ).toBeNull()
  })

  it('leaves the expiry a link has alone, so an expired link can be edited', () => {
    expect(expiryProblem(toLocalInput(link.expires_at), link, NOW)).toBeNull()
  })

  it('compares with the present when no time is given', () => {
    const present = Date.now() / 1000
    expect(expiryProblem(toLocalInput(present + 600), undefined)).toBeNull()
    expect(expiryProblem(toLocalInput(present - 600), undefined)).toBe(
      'Choose a time in the future.'
    )
  })

  it('refuses what is not a date', () => {
    expect(expiryProblem('soon', undefined, NOW)).toBe('Enter a date and time.')
  })
})

describe('createInput', () => {
  it('sends only what was filled in', () => {
    expect(createInput(empty)).toEqual({ target_url: 'https://example.com/a' })
  })

  it('sends everything that was', () => {
    const expires = toLocalInput(NOW + 3600)
    expect(
      createInput({
        target_url: 'https://example.com/a',
        slug: 'go',
        title: 'Launch',
        expires_at: expires,
        disabled: true,
        mobile_only: true,
        tags: ['Promo'],
      })
    ).toEqual({
      target_url: 'https://example.com/a',
      slug: 'go',
      title: 'Launch',
      expires_at: Math.floor((NOW + 3600) / 60) * 60,
      disabled: true,
      mobile_only: true,
      tags: ['Promo'],
    })
  })
})

describe('updateInput', () => {
  it('sends every field but an expiry left alone', () => {
    expect(updateInput(link, linkDefaults(link))).toEqual({
      target_url: 'https://example.com/a',
      slug: 'go',
      title: 'Launch',
      disabled: true,
      mobile_only: true,
      tags: ['Promo'],
    })
  })

  it('sends a changed expiry, and null to clear it', () => {
    const later = toLocalInput(NOW + 3600)
    expect(
      updateInput(link, { ...linkDefaults(link), expires_at: later }).expires_at
    ).toBe(Math.floor((NOW + 3600) / 60) * 60)
    const cleared = updateInput(link, {
      ...linkDefaults(link),
      expires_at: '',
      mobile_only: false,
      disabled: false,
    })
    expect(cleared.expires_at).toBeNull()
    expect(cleared.mobile_only).toBe(false)
    expect(cleared.disabled).toBe(false)
  })
})

describe('workspaceLabel', () => {
  it('names the personal workspace Personal and an organization by its name', () => {
    expect(workspaceLabel({ kind: 'personal', name: 'Ada' })).toBe('Personal')
    expect(workspaceLabel({ kind: 'organization', name: 'Acme' })).toBe('Acme')
  })
})

describe('reviewRows', () => {
  const value = (rows: ReturnType<typeof reviewRows>, label: string) =>
    rows.find((row) => row.label === label)?.value

  it('say what an empty form will make', () => {
    const rows = reviewRows(empty, 'Personal')
    expect(rows.map((row) => [row.label, row.step])).toEqual([
      ['Workspace', 1],
      ['Destination', 1],
      ['Slug', 1],
      ['Title', 2],
      ['Tags', 2],
      ['Expires', 2],
      ['Mobile only', 2],
      ['Disabled', 2],
    ])
    expect(value(rows, 'Workspace')).toBe('Personal')
    expect(value(rows, 'Destination')).toBe('https://example.com/a')
    expect(value(rows, 'Slug')).toBe('Generated when the link is created')
    expect(value(rows, 'Title')).toBe('None')
    expect(value(rows, 'Tags')).toBe('None')
    expect(value(rows, 'Expires')).toBe('Never')
    expect(value(rows, 'Mobile only')).toBe('No. Every device is redirected.')
    expect(value(rows, 'Disabled')).toBe('No')
  })

  it('say what a filled form will make', () => {
    const values = { ...linkDefaults(link), tags: ['Promo', 'Q4'] }
    const rows = reviewRows(values, 'Acme', 'en-US')
    expect(value(rows, 'Workspace')).toBe('Acme')
    expect(value(rows, 'Slug')).toBe('go')
    expect(value(rows, 'Title')).toBe('Launch')
    expect(value(rows, 'Tags')).toBe('Promo, Q4')
    expect(value(rows, 'Expires')).toBe(
      new Date(Math.floor((NOW - 3600) / 60) * 60_000).toLocaleString('en-US', {
        dateStyle: 'medium',
        timeStyle: 'short',
      })
    )
    expect(value(rows, 'Mobile only')).toBe(
      'Yes. Other devices see a QR code instead of the destination.'
    )
    expect(value(rows, 'Disabled')).toBe(
      'Yes. It answers 410 Gone until it is enabled.'
    )
  })
})

describe('previewBase', () => {
  it('takes the server base, else the edited link without its slug', () => {
    expect(previewBase('https://s.example', link)).toBe('https://s.example')
    expect(
      previewBase(undefined, { slug: 'go', short_url: 'https://h.example/go' })
    ).toBe('https://h.example')
    expect(
      previewBase(undefined, { slug: 'go', short_url: 'https://h.example/x' })
    ).toBeNull()
    expect(previewBase(undefined)).toBeNull()
    expect(previewBase('', undefined)).toBeNull()
  })
})

describe('destinationHost', () => {
  it('reads the host once the destination is an address', () => {
    expect(destinationHost(' https://Example.com:8443/a?b ')).toBe(
      'example.com:8443'
    )
    expect(destinationHost('http://example.org')).toBe('example.org')
    expect(destinationHost('example.com')).toBeNull()
    expect(destinationHost('ftp://example.com')).toBeNull()
    expect(destinationHost('')).toBeNull()
  })
})
