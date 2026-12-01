// Types mirror docs/API.md. Field names stay snake_case as on the wire.

export type Role = 'admin' | 'member'

export interface User {
  id: number
  email: string
  name: string
  role: Role
  totp_enabled: boolean
  disabled: boolean
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  last_login_at: number | null
}

export interface Session {
  user: User
  csrf_token: string
  /** The project's policy wants two-factor sign-in on before anything else. */
  totp_required: boolean
}

export interface MfaRequired {
  mfa_required: true
}

export type LoginResult = Session | MfaRequired

export interface SetupStatus {
  setup_required: boolean
}

export interface SetupUnlockResult {
  csrf_token: string
}

export interface SetupServerInput {
  public_url: string
  bind_host: string
  port: number
  behind_proxy: boolean
}

/** The database servers this build supports, beside a SQLite file. */
export type DatabaseServerKind = 'postgres'

export type SetupDatabaseInput =
  { kind: 'sqlite'; path: string } | { kind: DatabaseServerKind; url: string }

export interface SetupAdminInput {
  name: string
  email: string
  password: string
}

export interface SetupReview {
  public_url: string
  bind_host: string
  port: number
  behind_proxy: boolean
  database: string
  admin_email: string
}

export interface SetupInstallResult {
  public_url: string
  /**
   * The database had an administrator already, made by another server of
   * the installation: this server joined it and created no account.
   */
  joined: boolean
}

export interface TotpSetup {
  secret: string
  otpauth_url: string
}

export interface Page<T> {
  items: T[]
  total: number
  page: number
  per_page: number
}

export interface CreateUserInput {
  email: string
  name: string
  role: Role
  password: string
}

export interface UpdateUserInput {
  name?: string
  role?: Role
  disabled?: boolean
}

/** A member's role in a workspace (docs/adr/0011-organizations.md). */
export type WorkspaceRole = 'owner' | 'admin' | 'member' | 'viewer'

export interface Workspace {
  id: number
  kind: 'personal' | 'organization'
  name: string
  /** An organization's address; null for a personal workspace. */
  slug: string | null
  /** The signed-in user's role in it. */
  role: WorkspaceRole
  created_at: number
  /** What an organization says about itself; empty when it says nothing. */
  description: string
  /** Where its logo is served to members; null without one. */
  logo: string | null
  /** What a new link in an organization starts with; null for a personal workspace. */
  link_defaults: LinkDefaults | null
}

/** What an organization's admins set for the links created in it. */
export interface LinkDefaults {
  /** Days a new link lives; null for links that never expire. */
  expiry_days: number | null
  mobile_only: boolean
  /** Whether Members may choose their own slugs. */
  members_custom_slugs: boolean
}

/** An organization the signed-in user owned and deleted. */
export interface DeletedWorkspace extends Workspace {
  deleted_at: number
  deleted_by: number | null
}

/** A member of an organization, with their account's email and name. */
export interface Member {
  user_id: number
  email: string
  name: string
  role: WorkspaceRole
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
}

/**
 * An organization without a live owner, as site admins see it to repair:
 * its members, never its links.
 */
export interface OwnerlessOrganization {
  id: number
  name: string
  slug: string | null
  created_at: number
  members: Member[]
}

/** An invitation not accepted or revoked yet; expired ones are listed too. */
export interface Invitation {
  id: number
  workspace_id: number
  email: string
  role: WorkspaceRole
  created_at: number
  created_by: number | null
  expires_at: number
  /** When its link last went out; null when that was not recorded. */
  sent_at: number | null
  /** What became of that: by email, or `link` when handed to the inviter. */
  send_status: InvitationSendStatus | null
  /**
   * The invitation's link, only in the answer to creating it or sending it
   * again, and only when the server sends no email.
   */
  link: string | null
}

export type InvitationSendStatus = 'pending' | 'sent' | 'failed' | 'link'

/** Something that happened in an organization, for its admins and owners. */
export interface Activity {
  id: number
  created_at: number
  created_by: number | null
  created_by_email: string | null
  /** The organization API token that did it, when it was not a person. */
  token_name: string | null
  action: string
  target: string | null
  /** A few words on the target as it was then, such as an email or a slug. */
  detail: string | null
}

/** What a public invite page shows for an invitation token. */
export interface InvitationLookup {
  organization: { name: string; slug: string }
  email: string
  role: WorkspaceRole
  expires_at: number
  /** The invited email has an account: sign in instead of signing up. */
  registered: boolean
}

/** An organization's state after one change. */
export interface OrganizationVersion {
  version: number
  change: 'created' | 'updated' | 'deleted' | 'restored'
  changed_at: number
  changed_by: number | null
  name: string
  slug: string
  description: string
  logo_hash: string | null
}

/** A membership's state after one change. */
export interface MembershipVersion {
  version: number
  change: 'created' | 'updated' | 'deleted' | 'restored'
  changed_at: number
  changed_by: number | null
  user_id: number
  role: WorkspaceRole
}

/** A new organization; without a slug the server makes one from the name. */
export interface CreateOrganizationInput {
  name: string
  slug?: string
}

/** Owners change the name and address; admins and owners the description. */
export type UpdateOrganizationInput = Partial<
  CreateOrganizationInput & { description: string }
>

export interface InviteInput {
  email: string
  role: WorkspaceRole
}

export interface ShortLink {
  id: number
  workspace_id: number
  slug: string
  short_url: string
  target_url: string
  title: string
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  deleted_at: number | null
  deleted_by: number | null
  /** Unix seconds the link stops redirecting at; `null` for never. */
  expires_at: number | null
  /** Switched off by hand: it answers 410 like an expired link. */
  disabled: boolean
  /**
   * Only phones and tablets are redirected; other visitors get the QR code
   * of the short link (ADR 0021).
   */
  mobile_only: boolean
  /** Worked out by the server: disabled wins over expired. */
  status: LinkStatus
  /** Clicks counted so far. */
  clicks: number
  /** Names of its tags, in name order. */
  tags: string[]
  /** Set while a site admin has taken the link down (ADR 0016). */
  takedown: LinkTakedown | null
}

/** A takedown in force on a link, as its workspace's members see it. */
export interface LinkTakedown {
  taken_down_at: number
  /** Shown to the link's creator and the workspace's admins and owners only. */
  reason: string | null
}

/**
 * `taken_down` wins over `blocked` (its target's host is blocked), `blocked`
 * over `disabled`, and `disabled` over `expired`.
 */
export type LinkStatus =
  'active' | 'expired' | 'disabled' | 'blocked' | 'taken_down'

/** A range of UTC days, both included, each `YYYY-MM-DD`. */
export interface DayRange {
  from: string
  to: string
}

/** Clicks by people with one value of a breakdown. */
export interface ClickShare {
  name: string
  clicks: number
}

/** What detailed analytics kept of people's clicks in a range. */
export interface LinkAnalyticsDetail {
  /** Single clicks older than this many days are deleted. */
  retention_days: number
  /** Whether a GeoIP database is in use, so places are kept. */
  location: boolean
  /** Whether the installation downloads its GeoIP database and it is not in place yet. */
  location_pending: boolean
  /** Whose database the places come from, when its licence asks for a credit: `db-ip` (a link to db-ip.com) or `maxmind` (GeoLite's attribution line). */
  location_attribution: 'db-ip' | 'maxmind' | null
  /** Different pairs of address and user agent. */
  visitors: number
  devices: ClickShare[]
  systems: ClickShare[]
  browsers: ClickShare[]
  screens: { width: number; height: number; clicks: number }[]
  /** The 10 countries with most clicks, by ISO 3166-1 alpha-2 code. */
  countries: ClickShare[]
  /** Every country with clicks by people, most first, for the map. */
  countries_all: ClickShare[]
  cities: CityShare[]
}

/** Clicks by people from one city; `lat` and `lon` place it on the map when the server sends them. */
export interface CityShare {
  city: string
  country: string
  clicks: number
  lat?: number
  lon?: number
}

/** A workspace's dashboard figures over the last days. */
export interface WorkspaceSummary {
  workspace_id: number
  /** Where short links start: the short link host, else the dashboard's. */
  link_base: string
  /** Live links. */
  links: number
  from: string
  to: string
  range_clicks: number
  range_bots: number
  /** The same number of days just before `from`. */
  previous_clicks: number
  previous_bots: number
  series: { day: string; clicks: number; bots: number }[]
  /** Live links with the most clicks in the range, most first. */
  top_links: {
    id: number
    slug: string
    short_url: string
    title: string
    clicks: number
  }[]
  /** `null` while the installation keeps no row per click. */
  visitors: number | null
  /** People's clicks per country; `null` without detailed analytics and a GeoIP database. */
  countries: ClickShare[] | null
}

/** A link's analytics over a range of UTC days. */
export interface LinkAnalytics {
  link_id: number
  workspace_id: number
  slug: string
  target_url: string
  deleted: boolean
  /** All time. */
  total: number
  /** First and last day of the range, `YYYY-MM-DD`. */
  from: string
  to: string
  range_clicks: number
  /** Of them, the clicks that look like crawlers or link previews. */
  range_bots: number
  series: { day: string; clicks: number; bots: number }[]
  referrers: { host: string; clicks: number }[]
  /** `null` while the installation keeps no row per click. */
  detail: LinkAnalyticsDetail | null
}

/** One click as members may see it: never the visitor's address or user agent. */
export interface LinkClick {
  id: number
  /** Unix seconds. */
  at: number
  /** `phone`, `tablet`, `desktop` or `other`. */
  device: string
  system: string
  browser: string
  referrer_host: string
  bot: boolean
  /** CSS pixels; `null` when the browser did not report them. */
  screen_width: number | null
  screen_height: number | null
  /** ISO 3166-1 alpha-2; empty when unknown. */
  country: string
  city: string
}

/** A page of clicks, newest first; `next` is the `before` of the following page. */
export interface LinkClicksPage {
  items: LinkClick[]
  next: number | null
}

/** A link's state after one change. */
export interface LinkVersion {
  version: number
  change: 'created' | 'updated' | 'deleted' | 'restored'
  changed_at: number
  changed_by: number | null
  slug: string
  target_url: string
  title: string
  expires_at: number | null
  disabled: boolean
  mobile_only: boolean
  tags: string[]
}

/** A tag of a workspace: a label links carry, unique without regard to case. */
export interface Tag {
  id: number
  workspace_id: number
  name: string
  /** Live links that have it. */
  links: number
  created_at: number
  updated_at: number
  created_by: number | null
  updated_by: number | null
  deleted_at: number | null
  deleted_by: number | null
}

/** A new link; without a slug the server generates one. */
export interface CreateLinkInput {
  target_url: string
  slug?: string
  title?: string
  /** Must be in the future; `null` (when updating) clears it. */
  expires_at?: number | null
  disabled?: boolean
  /** Redirect only phones and tablets (ADR 0021). */
  mobile_only?: boolean
  /** Tag names; unknown ones are created. Replaces the tags when updating. */
  tags?: string[]
}

export type UpdateLinkInput = Partial<CreateLinkInput>

/** What a CSV import created. */
export interface ImportResult {
  created: number
}
