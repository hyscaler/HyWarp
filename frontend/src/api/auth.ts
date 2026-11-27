import { api } from './client'
import type { LoginResult, MfaRequired, Session } from './types'

export function isMfaRequired(result: LoginResult): result is MfaRequired {
  return 'mfa_required' in result && result.mfa_required === true
}

export const authApi = {
  login: (email: string, password: string) =>
    api.post<LoginResult>('/auth/login', { email, password }),
  loginTotp: (code: string) => api.post<Session>('/auth/login/totp', { code }),
  session: (signal?: AbortSignal) => api.get<Session>('/auth/session', signal),
  logout: () => api.post<void>('/auth/logout'),
}
