import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { Links } from '@/features/links'

const searchSchema = z.object({
  workspace: z.number().int().min(1).optional().catch(undefined),
  page: z.number().int().min(1).optional().catch(undefined),
  q: z.string().optional().catch(undefined),
  tag: z.string().optional().catch(undefined),
})

export const Route = createFileRoute('/_authenticated/links/')({
  validateSearch: searchSchema,
  component: Links,
})
