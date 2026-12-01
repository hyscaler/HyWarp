import { getRouteApi } from '@tanstack/react-router'
import { canChangeLink } from '@/lib/permissions'
import { useLink, useWorkspaces } from '@/hooks/use-links'
import { useCurrentUser } from '@/hooks/use-session'
import { useLinkedWorkspace } from '@/hooks/use-workspace'
import { LinkPage } from './components/link-page'
import { LinkWizard } from './components/link-wizard'

const route = getRouteApi('/_authenticated/links/$id/edit')

/** Edits a link in the same steps that create one, filled in. */
export function EditLink({ id }: { id: number }) {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const me = useCurrentUser()
  const link = useLink(id)
  const workspaces = useWorkspaces()
  const workspace = workspaces.data?.items.find(
    (item) => item.id === link.data?.workspace_id
  )
  // Opening a link of another workspace switches the dashboard to it; a
  // link the user may not see was never loaded.
  useLinkedWorkspace(link.data?.workspace_id)
  const loading = link.isPending || workspaces.isPending

  let notice: string | null = null
  if (link.isError || workspaces.isError || (!loading && !workspace)) {
    notice =
      'This link could not be loaded. It may have been deleted, or you may not be a member of its workspace.'
  } else if (link.data?.status === 'taken_down') {
    // A takedown is lifted only by a site admin (ADR 0016).
    notice =
      'A site admin took this link down. It cannot be changed until the takedown is lifted.'
  } else if (
    link.data &&
    workspace &&
    !canChangeLink(workspace.role, link.data, me?.id)
  ) {
    notice =
      'You can change only the links you created. Ask an admin of the workspace to change this one.'
  }

  return (
    <LinkPage
      wide
      title={link.data ? `Edit ${link.data.slug}` : 'Edit link'}
      description={link.data?.short_url}
      workspaceId={link.data?.workspace_id}
    >
      {notice ? (
        <p role='alert' className='text-sm'>
          {notice}
        </p>
      ) : loading ? (
        <p className='text-sm text-muted-foreground'>Loading the link...</p>
      ) : (
        link.data &&
        workspace && (
          <LinkWizard
            key={link.data.id}
            workspace={workspace}
            link={link.data}
            asked={search.step}
            onStep={(step, replace) =>
              navigate({
                search: (prev) => ({
                  ...prev,
                  step: step === 1 ? undefined : step,
                }),
                replace,
              })
            }
          />
        )
      )}
    </LinkPage>
  )
}
