import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { requireAdmin, requireSession } from '@/lib/guards'
import { Users } from '@/features/users'

const searchSchema = z.object({
  page: z.number().int().min(1).optional().catch(undefined),
})

export const Route = createFileRoute('/_authenticated/users/')({
  validateSearch: searchSchema,
  beforeLoad: async ({ context, location }) =>
    requireAdmin(await requireSession(context.queryClient, location.href)),
  component: Users,
})
