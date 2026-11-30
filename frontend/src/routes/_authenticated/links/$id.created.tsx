import { createFileRoute } from '@tanstack/react-router'
import { LinkCreated } from '@/features/links/link-created'

export const Route = createFileRoute('/_authenticated/links/$id/created')({
  component: function Page() {
    const { id } = Route.useParams()
    return <LinkCreated id={Number(id)} />
  },
})
