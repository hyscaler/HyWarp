import { api } from './client'
import type { LoginResult, MfaRequired, Session } from './types'

export function isMfaRequired(result: LoginResult): result is MfaRequired {
  return 'mfa_required' in result && result.mfa_required === true
}

export interface LoginInput {
  email: string
  password: string
  /** The solved challenge, once the server asked for one. */
  captcha_token?: string
}

export const authApi = {
  login: (input: LoginInput) => api.post<LoginResult>('/auth/login', input),
  loginTotp: (code: string) => api.post<Session>('/auth/login/totp', { code }),
  session: (signal?: AbortSignal) => api.get<Session>('/auth/session', signal),
  logout: () => api.post<void>('/auth/logout'),
}
