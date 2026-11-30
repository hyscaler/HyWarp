import { z } from 'zod'
import { createFileRoute, Navigate } from '@tanstack/react-router'
import { useLinkedWorkspace } from '@/hooks/use-workspace'
import { NotFoundError } from '@/features/errors/not-found-error'
import { ORGANIZATION_TABS } from '@/features/organizations/tabs'

const searchSchema = z.object({
  tab: z.enum(ORGANIZATION_TABS).optional().catch(undefined),
})

// A link to one organization: it becomes the workspace, then its settings
// open. One the user is not a member of is not found, whether or not it
// exists.
export const Route = createFileRoute('/_authenticated/organizations/$id')({
  validateSearch: searchSchema,
  component: function Page() {
    const { id } = Route.useParams()
    const { tab } = Route.useSearch()
    const number = Number(id)
    const linked = useLinkedWorkspace(
      Number.isSafeInteger(number) && number > 0 ? number : -1
    )
    if (linked === 'missing' || linked === 'none') return <NotFoundError />
    if (linked === 'loading') {
      return <p className='p-4 text-sm text-muted-foreground'>Loading...</p>
    }
    return <Navigate to='/organization' search={{ tab }} replace />
  },
})
