import { api } from './client'

/** Password resets and email confirmation, by links sent by email. */
export const emailApi = {
  forgot: (email: string) => api.post<void>('/auth/password/forgot', { email }),
  reset: (token: string, password: string) =>
    api.post<void>('/auth/password/reset', { token, password }),
  verify: (token: string) => api.post<void>('/auth/verify', { token }),
}
