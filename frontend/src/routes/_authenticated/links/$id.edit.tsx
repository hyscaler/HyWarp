import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { EditLink } from '@/features/links/edit-link'

const searchSchema = z.object({
  step: z
    .union([z.literal(1), z.literal(2), z.literal(3)])
    .optional()
    .catch(undefined),
})

export const Route = createFileRoute('/_authenticated/links/$id/edit')({
  validateSearch: searchSchema,
  component: function Page() {
    const { id } = Route.useParams()
    return <EditLink id={Number(id)} />
  },
})
