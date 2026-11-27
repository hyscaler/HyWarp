import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { AcceptInvitation } from '@/features/auth/invite'

const searchSchema = z.object({ token: z.string().catch('') })

export const Route = createFileRoute('/(auth)/invite')({
  validateSearch: searchSchema,
  component: function Page() {
    const { token } = Route.useSearch()
    return <AcceptInvitation token={token} />
  },
})
