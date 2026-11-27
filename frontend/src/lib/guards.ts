import type { QueryClient } from '@tanstack/react-query'
import { redirect } from '@tanstack/react-router'
import { hasStatus } from '@/api/errors'
import type { Session } from '@/api/types'
import {
  canOpenStep,
  firstOpenStep,
  type SetupStep,
  useSetupStore,
} from '@/stores/setup-store'
import { isInstallationPath, setupStepPath, TOTP_SETUP_PATH } from './paths'
import { sessionQueryOptions, setupStatusQueryOptions } from './queries'

/**
 * Root guard. While the server is in setup mode every page leads into the
 * wizard; once installed the wizard leads to the sign-in page.
 */
export async function ensureSetupState(
  queryClient: QueryClient,
  pathname: string
): Promise<void> {
  const status = await queryClient.ensureQueryData(setupStatusQueryOptions)
  const inWizard = isInstallationPath(pathname)
  if (status.setup_required && !inWizard) {
    throw redirect({ to: '/installation/step-1', replace: true })
  }
  if (!status.setup_required && inWizard) {
    throw redirect({ to: '/sign-in', replace: true })
  }
}

/** Authenticated layout guard: loads the session or goes to sign-in. */
export async function requireSession(
  queryClient: QueryClient,
  href: string
): Promise<Session> {
  try {
    return await queryClient.ensureQueryData(sessionQueryOptions)
  } catch (error) {
    if (hasStatus(error, 401)) {
      throw redirect({
        to: '/sign-in',
        search: { redirect: href },
        replace: true,
      })
    }
    throw error
  }
}

/**
 * The project's policy may want two-factor sign-in on before anything
 * else: every page leads to where it is turned on.
 */
export function requireTwoFactor(session: Session, pathname: string): void {
  if (session.totp_required && pathname !== TOTP_SETUP_PATH) {
    throw redirect({ to: TOTP_SETUP_PATH, replace: true })
  }
}

/** Admin-only pages send members to the 403 page. */
export function requireAdmin(session: Session): void {
  if (session.user.role !== 'admin') {
    throw redirect({ to: '/403', replace: true })
  }
}

/** A wizard step opens only after the steps before it were accepted. */
export function requireSetupStep(step: SetupStep): void {
  const { completed } = useSetupStore.getState()
  if (!canOpenStep(completed, step)) {
    throw redirect({
      to: setupStepPath(firstOpenStep(completed)),
      replace: true,
    })
  }
}
