import { api } from './client'
import { isApiError } from './errors'

export type CaptchaProvider = 'turnstile' | 'hcaptcha' | 'recaptcha'

/** Whether the public forms carry a challenge, and what shows it. */
export type CaptchaStatus =
  | { enabled: false }
  | { enabled: true; provider: CaptchaProvider; site_key: string }

export const captchaApi = {
  status: (signal?: AbortSignal) =>
    api.get<CaptchaStatus>('/auth/captcha', signal),
}

/**
 * What the server said about the challenge of a refused form, if it was the
 * challenge it refused.
 */
export function captchaError(error: unknown): string | undefined {
  return isApiError(error) ? error.errors.captcha_token : undefined
}
