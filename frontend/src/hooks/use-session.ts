import { useEffect } from 'react'
import { useQuery } from '@tanstack/react-query'
import { hasStatus } from '@/api/errors'
import { sessionQueryOptions } from '@/lib/queries'

/** The signed-in session, loaded by the authenticated route guard. */
export function useSession() {
  return useQuery(sessionQueryOptions)
}

export function useCurrentUser() {
  return useSession().data?.user ?? null
}

/**
 * Calls `onExpired` when a background refetch of the session answers 401,
 * for example after the session was ended from another device.
 */
export function useSessionExpiryRedirect(onExpired: () => void) {
  const { error } = useSession()
  const expired = hasStatus(error, 401)
  useEffect(() => {
    if (expired) onExpired()
  }, [expired, onExpired])
}
