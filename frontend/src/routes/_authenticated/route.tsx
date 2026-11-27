import { createFileRoute } from '@tanstack/react-router'
import { requireSession, requireTwoFactor } from '@/lib/guards'
import { AuthenticatedLayout } from '@/components/layout/authenticated-layout'

export const Route = createFileRoute('/_authenticated')({
  beforeLoad: async ({ context, location }) => {
    const session = await requireSession(context.queryClient, location.href)
    requireTwoFactor(session, location.pathname)
  },
  component: AuthenticatedLayout,
})
