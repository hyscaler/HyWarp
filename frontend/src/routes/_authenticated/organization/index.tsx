import { z } from 'zod'
import { createFileRoute } from '@tanstack/react-router'
import { Organization } from '@/features/organizations'
import { ORGANIZATION_TABS } from '@/features/organizations/tabs'

const searchSchema = z.object({
  tab: z.enum(ORGANIZATION_TABS).optional().catch(undefined),
  page: z.number().int().min(1).optional().catch(undefined),
  q: z.string().optional().catch(undefined),
})

export const Route = createFileRoute('/_authenticated/organization/')({
  validateSearch: searchSchema,
  component: Organization,
})
