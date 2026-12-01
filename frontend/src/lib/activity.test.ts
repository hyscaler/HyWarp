import { describe, expect, it } from 'vitest'
import { activityActor, describeActivity, sendStatusLabel } from './activity'

const say = (action: string, detail: string | null = null) =>
  describeActivity({ action, detail })

describe('describeActivity', () => {
  it('says what happened with the detail the server kept', () => {
    const cases: [string, string, string][] = [
      ['organization.created', 'Acme', 'created the organization'],
      ['organization.updated', 'name, address', 'changed the name, address'],
      ['organization.deleted', '', 'deleted the organization'],
      ['organization.restored', '', 'restored the organization'],
      [
        'organization.transferred',
        'bob@example.com',
        'made bob@example.com the owner and became an admin',
      ],
      ['organization.logo_set', 'image/png', 'set the logo'],
      ['organization.logo_removed', '', 'removed the logo'],
      ['member.joined', 'bob@example.com', 'joined'],
      ['member.left', 'bob@example.com', 'left'],
      ['member.removed', 'bob@example.com', 'removed bob@example.com'],
      [
        'member.role_changed',
        'bob@example.com to admin',
        'changed the role of bob@example.com to admin',
      ],
      [
        'invitation.created',
        'cy@example.com as viewer',
        'invited cy@example.com as viewer',
      ],
      [
        'invitation.resent',
        'cy@example.com',
        'sent the invitation of cy@example.com again',
      ],
      [
        'invitation.revoked',
        'cy@example.com',
        'revoked the invitation of cy@example.com',
      ],
      ['link.created', 'promo', 'created the link promo'],
      ['link.updated', 'promo', 'changed the link promo'],
      ['link.deleted', 'promo', 'deleted the link promo'],
      ['link.restored', 'promo', 'restored the link promo'],
      ['link.imported', '12 links', 'imported 12 links'],
      ['tag.created', 'news', 'created the tag news'],
      ['tag.updated', 'news', 'renamed a tag to news'],
      ['tag.deleted', 'news', 'deleted the tag news'],
      ['tag.restored', 'news', 'restored the tag news'],
    ]
    for (const [action, detail, expected] of cases) {
      expect(say(action, detail)).toBe(expected)
    }
  })

  it('reads without a detail, as events recorded earlier have none', () => {
    const cases: [string, string][] = [
      ['organization.updated', 'changed the settings'],
      [
        'organization.transferred',
        'made another member the owner and became an admin',
      ],
      [
        'organization.ownerless',
        'deleted the account of the last owner, leaving no owner',
      ],
      ['member.removed', 'removed a member'],
      ['member.role_changed', 'changed a role'],
      [
        'member.promoted',
        'deleted the account of the last owner, so the longest-standing member became the owner',
      ],
      ['member.owner_appointed', 'appointed an owner as a site admin'],
      ['invitation.created', 'invited someone'],
      ['invitation.resent', 'sent the invitation of someone again'],
      ['invitation.revoked', 'revoked the invitation of someone'],
      ['link.created', 'created the link'],
      ['link.updated', 'changed the link'],
      ['link.deleted', 'deleted the link'],
      ['link.restored', 'restored the link'],
      ['link.imported', 'imported links'],
      ['tag.created', 'created the tag'],
      ['tag.updated', 'renamed a tag'],
      ['tag.deleted', 'deleted the tag'],
      ['tag.restored', 'restored the tag'],
    ]
    for (const [action, expected] of cases) {
      expect(say(action)).toBe(expected)
      expect(say(action, '')).toBe(expected)
    }
  })

  it('shows an action it has no words for as recorded', () => {
    expect(say('something.new', 'x')).toBe('something.new')
    expect(say('toString')).toBe('toString')
  })
})

describe('activityActor', () => {
  it('names who did it, or the server', () => {
    expect(activityActor({ created_by_email: 'ada@example.com' })).toBe(
      'ada@example.com'
    )
    expect(activityActor({ created_by_email: null })).toBe('The server')
    expect(activityActor({ created_by_email: null }, 'System')).toBe('System')
  })

  it('names an API token before anyone else', () => {
    expect(
      activityActor({ created_by_email: null, token_name: 'Deploy script' })
    ).toBe('Deploy script (API token)')
    expect(
      activityActor({ created_by_email: 'ada@example.com', token_name: null })
    ).toBe('ada@example.com')
  })

  it('says what the link defaults and token events were', () => {
    expect(say('organization.link_defaults_changed')).toBe(
      'changed the link defaults'
    )
    expect(say('org_token.created', 'Deploy script')).toBe(
      'created the API token Deploy script'
    )
    expect(say('org_token.revoked', 'Deploy script')).toBe(
      'revoked the API token Deploy script'
    )
    expect(say('org_token.created')).toBe('created the API token')
    expect(say('org_token.revoked')).toBe('revoked the API token')
  })
})

describe('sendStatusLabel', () => {
  it('names each outcome of sending an invitation', () => {
    expect(sendStatusLabel('pending')).toBe('Sending')
    expect(sendStatusLabel('sent')).toBe('Sent')
    expect(sendStatusLabel('failed')).toBe('Not sent')
    expect(sendStatusLabel('link')).toBe('By link')
    expect(sendStatusLabel(null)).toBe('Not recorded')
  })
})
