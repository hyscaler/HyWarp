export const queryKeys = {
  setupStatus: ['setup', 'status'] as const,
  setupReview: ['setup', 'review'] as const,
  session: ['auth', 'session'] as const,
  users: ['users'] as const,
  usersPage: (page: number, perPage: number) =>
    ['users', { page, perPage }] as const,
  deletedUsers: (page: number, perPage: number) =>
    ['users', 'deleted', { page, perPage }] as const,
  userHistory: (id: number) => ['users', id, 'history'] as const,
  /** Under `users`: deleting or restoring a user changes it. */
  ownerlessOrganizations: ['users', 'ownerless-organizations'] as const,
  tokens: ['tokens'] as const,
  myTokens: ['tokens', 'mine'] as const,
  allTokens: ['tokens', 'all'] as const,
  audit: (page: number, perPage: number) =>
    ['audit', { page, perPage }] as const,
  workspaces: ['workspaces'] as const,
  organizations: ['organizations'] as const,
  organization: (id: number) => ['organizations', id] as const,
  organizationMembers: (id: number) =>
    ['organizations', id, 'members'] as const,
  organizationMembersPage: (
    id: number,
    q: string,
    page: number,
    perPage: number
  ) => ['organizations', id, 'members', { q, page, perPage }] as const,
  organizationInvitations: (id: number, page: number, perPage: number) =>
    ['organizations', id, 'invitations', { page, perPage }] as const,
  organizationTokens: (id: number) => ['organizations', id, 'tokens'] as const,
  organizationActivity: (id: number, page: number, perPage: number) =>
    ['organizations', id, 'activity', { page, perPage }] as const,
  deletedOrganizations: ['organizations', 'deleted'] as const,
  invitation: (token: string) => ['invitations', token] as const,
  links: ['links'] as const,
  linksPage: (
    workspaceId: number,
    q: string,
    tag: string,
    page: number,
    perPage: number
  ) => ['links', workspaceId, { q, tag, page, perPage }] as const,
  deletedLinks: (workspaceId: number, page: number, perPage: number) =>
    ['links', workspaceId, 'deleted', { page, perPage }] as const,
  /** Under `links`: every write to a link refreshes it. */
  link: (id: number) => ['links', 'one', id] as const,
  /** Under `links`: a new or deleted link changes the figures. */
  workspaceSummary: (workspaceId: number, days: number) =>
    ['links', 'summary', workspaceId, days] as const,
  linkHistory: (id: number) => ['links', 'history', id] as const,
  linkAnalytics: (id: number, range: { from: string; to: string } | null) =>
    ['links', 'analytics', id, range] as const,
  linkClicks: (id: number, range: { from: string; to: string }) =>
    ['links', 'clicks', id, range] as const,
  tags: ['tags'] as const,
  workspaceTags: (workspaceId: number) => ['tags', workspaceId] as const,
  deletedTags: (workspaceId: number) =>
    ['tags', workspaceId, 'deleted'] as const,
  blockedHosts: ['blocked-hosts'] as const,
  liveBlockedHosts: ['blocked-hosts', 'live'] as const,
  deletedBlockedHosts: ['blocked-hosts', 'deleted'] as const,
  blockedHostHistory: (id: number) => ['blocked-hosts', id, 'history'] as const,
  takedowns: ['takedowns'] as const,
  liveTakedowns: ['takedowns', 'live'] as const,
  liftedTakedowns: ['takedowns', 'lifted'] as const,
  takedownHistory: (id: number) => ['takedowns', id, 'history'] as const,
}
