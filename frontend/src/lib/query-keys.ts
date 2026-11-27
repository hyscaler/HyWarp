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
  tokens: ['tokens'] as const,
  myTokens: ['tokens', 'mine'] as const,
  allTokens: ['tokens', 'all'] as const,
  audit: (page: number, perPage: number) =>
    ['audit', { page, perPage }] as const,
  workspaces: ['workspaces'] as const,
  links: ['links'] as const,
  linksPage: (workspaceId: number, q: string, page: number, perPage: number) =>
    ['links', workspaceId, { q, page, perPage }] as const,
  deletedLinks: (workspaceId: number, page: number, perPage: number) =>
    ['links', workspaceId, 'deleted', { page, perPage }] as const,
  linkHistory: (id: number) => ['links', 'history', id] as const,
  linkStats: (id: number, days: number) =>
    ['links', 'stats', id, days] as const,
}
