import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { requireAdmin, requireSession } from '@/lib/guards'
import { Audit } from '@/features/audit'

const searchSchema = z.object({
  page: z.number().int().min(1).optional().catch(undefined),
})

export const Route = createFileRoute('/_authenticated/audit/')({
  validateSearch: searchSchema,
  beforeLoad: async ({ context, location }) =>
    requireAdmin(await requireSession(context.queryClient, location.href)),
  component: Audit,
})
