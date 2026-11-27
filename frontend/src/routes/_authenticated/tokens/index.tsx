import { createFileRoute } from '@tanstack/react-router'
import { requireAdmin, requireSession } from '@/lib/guards'
import { Tokens } from '@/features/tokens'

export const Route = createFileRoute('/_authenticated/tokens/')({
  beforeLoad: async ({ context, location }) =>
    requireAdmin(await requireSession(context.queryClient, location.href)),
  component: Tokens,
})
