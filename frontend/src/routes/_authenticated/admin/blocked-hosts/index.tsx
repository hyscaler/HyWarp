import { createFileRoute } from '@tanstack/react-router'
import { requireAdmin, requireSession } from '@/lib/guards'
import { BlockedHosts } from '@/features/blocked-hosts'

export const Route = createFileRoute('/_authenticated/admin/blocked-hosts/')({
  beforeLoad: async ({ context, location }) =>
    requireAdmin(await requireSession(context.queryClient, location.href)),
  component: BlockedHosts,
})
