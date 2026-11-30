import { api } from './client'

export interface ForgotInput {
  email: string
  /** The solved challenge, when the server has a CAPTCHA on. */
  captcha_token?: string
}

/** Password resets and email confirmation, by links sent by email. */
export const emailApi = {
  forgot: (input: ForgotInput) =>
    api.post<void>('/auth/password/forgot', input),
  reset: (token: string, password: string) =>
    api.post<void>('/auth/password/reset', { token, password }),
  verify: (token: string) => api.post<void>('/auth/verify', { token }),
}
