import { api } from './client'

export type SsoStatus = { enabled: false } | { enabled: true; name: string }

export const ssoApi = {
  status: (signal?: AbortSignal) => api.get<SsoStatus>('/auth/sso', signal),
  /** Where the browser goes to sign in with the provider. */
  startUrl: (redirect?: string) => {
    const query = redirect ? `?${new URLSearchParams({ redirect })}` : ''
    return `/api/v1/auth/sso/start${query}`
  },
}

/** What a failed single sign-on means, by the code the server sends back. */
export function ssoErrorMessage(code: string): string {
  switch (code) {
    case 'cancelled':
      return 'Single sign-on was cancelled.'
    case 'expired':
      return 'The sign-in took too long or was already used. Try again.'
    case 'no_account':
      return 'No account uses that email. Ask an administrator for one.'
    case 'disabled':
      return 'That account is disabled.'
    case 'unverified':
      return 'The sign-on provider did not confirm your email.'
    default:
      return 'Single sign-on failed. Try again, or sign in with your password.'
  }
}
