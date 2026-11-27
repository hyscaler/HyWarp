import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { VerifyEmail } from '@/features/auth/email'

const searchSchema = z.object({ token: z.string().catch('') })

export const Route = createFileRoute('/(auth)/verify-email')({
  validateSearch: searchSchema,
  component: function Page() {
    const { token } = Route.useSearch()
    return <VerifyEmail token={token} />
  },
})
