import { createFileRoute } from '@tanstack/react-router'
import { OrganizationSettings } from '@/features/organizations/settings'

export const Route = createFileRoute('/_authenticated/organizations/$id')({
  component: function Page() {
    const { id } = Route.useParams()
    return <OrganizationSettings id={Number(id)} />
  },
})
