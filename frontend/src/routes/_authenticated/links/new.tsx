import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { NewLink } from '@/features/links/new-link'

const searchSchema = z.object({
  workspace: z.number().int().min(1).optional().catch(undefined),
  step: z
    .union([z.literal(1), z.literal(2), z.literal(3)])
    .optional()
    .catch(undefined),
})

export const Route = createFileRoute('/_authenticated/links/new')({
  validateSearch: searchSchema,
  component: NewLink,
})
