import type { SetupStep } from '@/stores/setup-store'

export const SIGN_IN_PATH = '/sign-in'
/** Where a signed-in user lands. */
export const HOME_PATH = '/dashboard'
/** Where two-factor sign-in is turned on. */
export const TOTP_SETUP_PATH = '/settings/account'
export const INSTALLATION_PREFIX = '/installation'

const PUBLIC_PATHS = [
  '/',
  '/sign-in',
  '/sign-up',
  '/forgot-password',
  '/reset-password',
  '/verify-email',
  '/invite',
  '/otp',
  '/401',
  '/403',
  '/404',
  '/500',
  '/503',
]

export function isInstallationPath(pathname: string): boolean {
  return (
    pathname === INSTALLATION_PREFIX ||
    pathname.startsWith(`${INSTALLATION_PREFIX}/`)
  )
}

/** Pages that render without a session. */
export function isPublicPath(pathname: string): boolean {
  return PUBLIC_PATHS.includes(pathname) || isInstallationPath(pathname)
}

export function setupStepPath(step: SetupStep) {
  return `${INSTALLATION_PREFIX}/step-${step}` as const
}

/**
 * Accepts a post sign-in target only when it is a path on this origin, and
 * never one that leads back into the sign-in flow.
 */
export function safeRedirect(
  target: unknown,
  fallback: string = HOME_PATH
): string {
  if (typeof target !== 'string' || target.length === 0) return fallback
  if (!target.startsWith('/') || target.startsWith('//')) return fallback
  if (target.includes('\\')) return fallback
  const pathname = target.split(/[?#]/)[0]
  if (pathname === '/sign-in' || pathname === '/otp') return fallback
  if (isInstallationPath(pathname)) return fallback
  return target
}
