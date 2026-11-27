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
