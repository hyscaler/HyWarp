import type { Activity, InvitationSendStatus } from '@/api/types'

// What an organization's activity log says for each recorded action. The
// detail is a few words the server kept with the event: a member's email,
// a link's slug, a tag's name. Events recorded before details were kept
// have none, so every phrase reads without one too.

type Phrase = (detail: string | null) => string

const PHRASES: Record<string, Phrase> = {
  'organization.created': () => 'created the organization',
  'organization.updated': (detail) =>
    detail ? `changed the ${detail}` : 'changed the settings',
  'organization.deleted': () => 'deleted the organization',
  'organization.restored': () => 'restored the organization',
  'organization.transferred': (detail) =>
    `made ${detail ?? 'another member'} the owner and became an admin`,
  'organization.logo_set': () => 'set the logo',
  'organization.logo_removed': () => 'removed the logo',
  'organization.ownerless': () =>
    'deleted the account of the last owner, leaving no owner',
  'member.joined': () => 'joined',
  'member.left': () => 'left',
  'member.removed': (detail) => `removed ${detail ?? 'a member'}`,
  'member.role_changed': (detail) =>
    detail ? `changed the role of ${detail}` : 'changed a role',
  'member.promoted': () =>
    'deleted the account of the last owner, so the longest-standing member became the owner',
  'member.owner_appointed': () => 'appointed an owner as a site admin',
  'invitation.created': (detail) => `invited ${detail ?? 'someone'}`,
  'invitation.resent': (detail) =>
    `sent the invitation of ${detail ?? 'someone'} again`,
  'invitation.revoked': (detail) =>
    `revoked the invitation of ${detail ?? 'someone'}`,
  'link.created': (detail) => `created the link ${detail ?? ''}`.trim(),
  'link.updated': (detail) => `changed the link ${detail ?? ''}`.trim(),
  'link.deleted': (detail) => `deleted the link ${detail ?? ''}`.trim(),
  'link.restored': (detail) => `restored the link ${detail ?? ''}`.trim(),
  'link.imported': (detail) => `imported ${detail ?? 'links'}`,
  'organization.link_defaults_changed': () => 'changed the link defaults',
  'org_token.created': (detail) =>
    `created the API token ${detail ?? ''}`.trim(),
  'org_token.revoked': (detail) =>
    `revoked the API token ${detail ?? ''}`.trim(),
  'tag.created': (detail) => `created the tag ${detail ?? ''}`.trim(),
  'tag.updated': (detail) =>
    detail ? `renamed a tag to ${detail}` : 'renamed a tag',
  'tag.deleted': (detail) => `deleted the tag ${detail ?? ''}`.trim(),
  'tag.restored': (detail) => `restored the tag ${detail ?? ''}`.trim(),
}

/** What happened, in words; an action without a phrase reads as recorded. */
export function describeActivity(
  event: Pick<Activity, 'action' | 'detail'>
): string {
  return Object.prototype.hasOwnProperty.call(PHRASES, event.action)
    ? PHRASES[event.action](event.detail || null)
    : event.action
}

/** Who did it: an API token by its name, a person by email, or else `fallback`. */
export function activityActor(
  event: { created_by_email: string | null; token_name?: string | null },
  fallback = 'The server'
): string {
  if (event.token_name) return `${event.token_name} (API token)`
  return event.created_by_email ?? fallback
}

/** How an invitation's last send went, in a word or two. */
export function sendStatusLabel(status: InvitationSendStatus | null): string {
  switch (status) {
    case 'pending':
      return 'Sending'
    case 'sent':
      return 'Sent'
    case 'failed':
      return 'Not sent'
    case 'link':
      return 'By link'
    default:
      return 'Not recorded'
  }
}
