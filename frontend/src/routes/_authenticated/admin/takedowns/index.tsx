import { createFileRoute } from '@tanstack/react-router'
import { requireAdmin, requireSession } from '@/lib/guards'
import { Takedowns } from '@/features/takedowns'

export const Route = createFileRoute('/_authenticated/admin/takedowns/')({
  beforeLoad: async ({ context, location }) =>
    requireAdmin(await requireSession(context.queryClient, location.href)),
  component: Takedowns,
})
