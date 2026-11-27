import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { ResetPassword } from '@/features/auth/email'

const searchSchema = z.object({ token: z.string().catch('') })

export const Route = createFileRoute('/(auth)/reset-password')({
  validateSearch: searchSchema,
  component: function Page() {
    const { token } = Route.useSearch()
    return <ResetPassword token={token} />
  },
})
