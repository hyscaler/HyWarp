import { api } from './client'
import type { Session } from './types'

export interface SignUpInput {
  name: string
  email: string
  password: string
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
