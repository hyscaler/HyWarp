import { useEffect } from 'react'
import { getRouteApi } from '@tanstack/react-router'
import { canCreateLinks } from '@/lib/permissions'
import { workspaceName } from '@/lib/workspaces'
import { useLinkedWorkspace, useWorkspace } from '@/hooks/use-workspace'
import { NotFoundError } from '@/features/errors/not-found-error'
import { LinkPage } from './components/link-page'
import { LinkWizard } from './components/link-wizard'

const route = getRouteApi('/_authenticated/links/new')

/** Creates a link in the workspace chosen in the sidebar, a step at a time. */
export function NewLink() {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const workspaces = useWorkspace()
  const workspace = workspaces.current
  // A link that names a workspace chooses it, then drops the name.
  const linked = useLinkedWorkspace(search.workspace)
  useEffect(() => {
    if (linked === 'selected') {
      navigate({
        search: (prev) => ({ ...prev, workspace: undefined }),
        replace: true,
      })
    }
  }, [linked, navigate])

  if (linked === 'missing') return <NotFoundError />
  const allowed = workspace !== null && canCreateLinks(workspace.role)

  return (
    <LinkPage
      wide
      title='New link'
      description='A short link that redirects to any address.'
    >
      {workspaces.isPending && (
        <p className='text-sm text-muted-foreground'>
          Loading your workspaces...
        </p>
      )}
      {workspaces.isError && (
        <p role='alert' className='text-sm'>
          Your workspaces could not be loaded. Reload the page to try again.
        </p>
      )}
      {workspace && !allowed && (
        <p role='alert' className='text-sm'>
          You are a viewer in {workspaceName(workspace)}, and viewers cannot
          create links. Choose another workspace in the sidebar, or ask an admin
          for the member role.
        </p>
      )}
      {workspace && allowed && linked !== 'loading' && (
        <LinkWizard
          key={workspace.id}
          workspace={workspace}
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
      )}
    </LinkPage>
  )
}
