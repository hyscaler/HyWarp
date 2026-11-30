import { api } from './client'
import type { Session } from './types'

export interface SignUpInput {
  name: string
  email: string
  password: string
  /** Creates an organization with the new member as its Owner. */
  organization_name?: string
  organization_slug?: string
  /** The token of an invitation sent to this email. */
  invitation?: string
  /** The solved challenge, when the server has a CAPTCHA on. */
  captcha_token?: string
}

/** A sign-up that must confirm its email first: no session yet. */
export interface VerificationRequired {
  verification_required: true
}

export type SignUpResult = Session | VerificationRequired

export const signUpApi = {
  signUp: (input: SignUpInput) =>
    api.post<SignUpResult>('/auth/sign-up', input),
}
