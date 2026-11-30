import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { LinkAnalytics } from '@/features/links/link-analytics'

const searchSchema = z.object({
  from: z.string().optional().catch(undefined),
  to: z.string().optional().catch(undefined),
})

export const Route = createFileRoute('/_authenticated/links/$id/analytics')({
  validateSearch: searchSchema,
  component: function Page() {
    const { id } = Route.useParams()
    return <LinkAnalytics id={Number(id)} />
  },
})
