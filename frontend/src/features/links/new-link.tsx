import { getRouteApi } from '@tanstack/react-router'
import { canCreateLinks } from '@/lib/permissions'
import { useWorkspaces } from '@/hooks/use-links'
import { LinkPage } from './components/link-page'
import { LinkWizard } from './components/link-wizard'

const route = getRouteApi('/_authenticated/links/new')

/** Creates a link in the workspace the list had selected, a step at a time. */
export function NewLink() {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const workspaces = useWorkspaces()
  // Viewers cannot create links; the personal workspace always can.
  const choices = (workspaces.data?.items ?? []).filter((workspace) =>
    canCreateLinks(workspace.role)
  )
  const workspace =
    choices.find((choice) => choice.id === search.workspace) ?? choices[0]

  return (
    <LinkPage
      title='New link'
      description='A short link that redirects to any address.'
      workspaceId={workspace?.id}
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
      {workspace && (
        <LinkWizard
          workspace={workspace}
          choices={choices}
          onWorkspace={(id) =>
            navigate({
              search: (prev) => ({ ...prev, workspace: id }),
              replace: true,
            })
          }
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
