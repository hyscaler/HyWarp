import { api } from './client'
import type { TotpSetup, User } from './types'

export const meApi = {
  updateProfile: (name: string) => api.patch<User>('/me', { name }),
  changePassword: (current_password: string, new_password: string) =>
    api.post<void>('/me/password', { current_password, new_password }),
  totpSetup: () => api.post<TotpSetup>('/me/totp/setup'),
  totpEnable: (code: string) => api.post<User>('/me/totp/enable', { code }),
  totpDisable: (password: string) =>
    api.post<User>('/me/totp/disable', { password }),
}
