import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { SignUp } from '@/features/auth/sign-up'

// An invitation link leads here with the token and the invited email.
const searchSchema = z.object({
  invitation: z.string().optional().catch(undefined),
  email: z.string().optional().catch(undefined),
})

export const Route = createFileRoute('/(auth)/sign-up')({
  validateSearch: searchSchema,
  component: SignUp,
})
