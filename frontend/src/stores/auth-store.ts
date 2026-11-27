import { create } from 'zustand'
import type { Session, User } from '@/api/types'

/**
 * Who is signed in and the CSRF token for unsafe requests. Held in memory
 * only: a reload asks `GET /auth/session` again, which answers a fresh token.
 */
interface AuthState {
  user: User | null
  csrfToken: string | null
  setSession: (session: Session) => void
  setUser: (user: User) => void
  setCsrfToken: (token: string) => void
  reset: () => void
}

export const useAuthStore = create<AuthState>()((set) => ({
  user: null,
  csrfToken: null,
  setSession: (session) =>
    set({ user: session.user, csrfToken: session.csrf_token }),
  setUser: (user) => set({ user }),
  setCsrfToken: (csrfToken) => set({ csrfToken }),
  reset: () => set({ user: null, csrfToken: null }),
}))

export const isAdmin = (user: User | null | undefined): boolean =>
  user?.role === 'admin'
