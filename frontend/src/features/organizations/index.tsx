import { useState } from 'react'
import { getRouteApi, Link } from '@tanstack/react-router'
import { Plus } from 'lucide-react'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import type { Workspace } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import { canEditProfile } from '@/lib/permissions'
import { cn } from '@/lib/utils'
import {
  useDeletedOrganizations,
  useRestoreOrganization,
} from '@/hooks/use-organizations'
import { useWorkspace } from '@/hooks/use-workspace'
import { Button } from '@/components/ui/button'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { RelativeTime } from '@/components/relative-time'
import { WorkspaceAvatar } from '@/components/workspace-avatar'
import { OrganizationDialog } from './components/organization-dialog'
import { ActivityTab } from './settings/activity-tab'
import { DangerTab } from './settings/danger-tab'
import { DefaultsTab } from './settings/defaults-tab'
import { GeneralTab } from './settings/general-tab'
import { InvitationsTab } from './settings/invitations-tab'
import { MembersTab } from './settings/members-tab'
import { TokensTab } from './settings/tokens-tab'
import { ORGANIZATION_TABS, type OrganizationTab } from './tabs'

const route = getRouteApi('/_authenticated/organization/')

const TAB_TITLES: Record<OrganizationTab, string> = {
  general: 'General',
  members: 'Members',
  invitations: 'Invitations',
  defaults: 'Link defaults',
  tokens: 'API tokens',
  activity: 'Activity',
  danger: 'Danger zone',
}

const ADMIN_TABS: readonly OrganizationTab[] = [
  'invitations',
  'defaults',
  'tokens',
  'activity',
]

/** Invitations, link defaults, API tokens and activity are for admins and owners; the rest for every member. */
function tabsFor(organization: Workspace): OrganizationTab[] {
  return ORGANIZATION_TABS.filter(
    (tab) => !ADMIN_TABS.includes(tab) || canEditProfile(organization.role)
  )
}

/** The organizations the user owned and deleted, to restore. */
function DeletedOrganizations() {
  const deleted = useDeletedOrganizations()
  const restore = useRestoreOrganization()
  const { select } = useWorkspace()
  const items = deleted.data?.items ?? []
  if (items.length === 0) return null
  return (
    <section className='flex flex-col gap-3 pt-4'>
      <h2 className='text-base font-semibold'>Deleted organizations</h2>
      <p className='text-sm text-muted-foreground'>
        Restoring one brings back its links, members and address.
      </p>
      <ListTable caption='Deleted organizations'>
        <ListHeader>
          <ListHead>Organization</ListHead>
          <ListHead>Deleted</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>
          {items.map((org) => (
            <ListRow key={org.id}>
              <ListCell kind='primary'>
                <div className='font-medium'>{org.name}</div>
                <div className='font-mono text-xs text-muted-foreground'>
                  {org.slug}
                </div>
              </ListCell>
              <ListCell label='Deleted'>
                <RelativeTime seconds={org.deleted_at} />
              </ListCell>
              <ListCell kind='actions'>
                <Button
                  variant='outline'
                  size='sm'
                  disabled={restore.isPending}
                  onClick={() =>
                    restore.mutate(org.id, {
                      onSuccess: () => {
                        toast.success(`${org.name} is restored.`)
                        select(org.id)
                      },
                      onError: (error) =>
                        hasStatus(error, 409)
                          ? toast.error(
                              `Another organization uses ${org.slug} now. Change that one's address first.`
                            )
                          : handleServerError(error),
                    })
                  }
                >
                  Restore
                  <span className='sr-only'> {org.name}</span>
                </Button>
              </ListCell>
            </ListRow>
          ))}
        </ListBody>
      </ListTable>
    </section>
  )
}

/** What the Organization page shows while Personal is the workspace. */
function PersonalWorkspace() {
  const [creating, setCreating] = useState(false)
  return (
    <>
      <div className='max-w-2xl space-y-3'>
        <h1 className='text-2xl font-semibold tracking-tight sm:text-3xl'>
          Personal
        </h1>
        <p>
          Personal is your own workspace. Only you see its links, and it has no
          members, invitations or settings.
        </p>
        <p className='text-muted-foreground'>
          To share links with a team, create an organization and invite its
          members. You can switch between Personal and your organizations at the
          top of the sidebar.
        </p>
        <Button onClick={() => setCreating(true)}>
          <Plus aria-hidden='true' /> Create organization
        </Button>
      </div>
      <DeletedOrganizations />
      {creating && <OrganizationDialog onClose={() => setCreating(false)} />}
    </>
  )
}

/** The settings of the organization chosen in the sidebar, a tab at a time. */
export function Organization() {
  const search = route.useSearch()
  const { current, isPending, isError } = useWorkspace()

  let body: React.ReactNode
  if (isPending) {
    body = <p className='text-sm text-muted-foreground'>Loading...</p>
  } else if (isError || !current) {
    body = (
      <p role='alert' className='text-sm'>
        Your workspaces could not be loaded. Reload the page to try again.
      </p>
    )
  } else if (current.kind === 'personal') {
    body = <PersonalWorkspace />
  } else {
    const tabs = tabsFor(current)
    const tab = tabs.find((name) => name === search.tab) ?? 'general'
    body = (
      <>
        <div className='flex items-center gap-3'>
          <WorkspaceAvatar workspace={current} className='size-12 text-base' />
          <div className='min-w-0'>
            <h1 className='truncate text-2xl font-semibold tracking-tight sm:text-3xl'>
              {current.name}
            </h1>
            <p className='text-muted-foreground'>
              {current.description ||
                `You are ${current.role === 'member' || current.role === 'viewer' ? 'a' : 'an'} ${current.role} of this organization.`}
            </p>
          </div>
        </div>
        <nav
          aria-label='Organization settings'
          className='-mx-4 overflow-x-auto border-b px-4'
        >
          <ul className='flex gap-1'>
            {tabs.map((name) => (
              <li key={name} className='shrink-0'>
                <Link
                  to='/organization'
                  search={name === 'general' ? {} : { tab: name }}
                  aria-current={name === tab ? 'page' : undefined}
                  // On a phone the tabs scroll: keep the open one in view.
                  ref={
                    name === tab
                      ? (element) =>
                          element?.scrollIntoView?.({
                            block: 'nearest',
                            inline: 'nearest',
                          })
                      : undefined
                  }
                  className={cn(
                    'inline-flex min-h-11 items-center border-b-2 px-3 text-sm whitespace-nowrap outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset',
                    name === tab
                      ? 'border-primary font-semibold text-foreground'
                      : 'border-transparent text-muted-foreground hover:border-border hover:text-foreground'
                  )}
                >
                  {TAB_TITLES[name]}
                </Link>
              </li>
            ))}
          </ul>
        </nav>
        {tab === 'general' && (
          <GeneralTab
            key={`${current.id}/${current.name}/${current.slug}/${current.description}`}
            organization={current}
          />
        )}
        {tab === 'members' && (
          <MembersTab key={current.id} organization={current} />
        )}
        {tab === 'invitations' && (
          <InvitationsTab key={current.id} organization={current} />
        )}
        {tab === 'defaults' && (
          <DefaultsTab key={current.id} organization={current} />
        )}
        {tab === 'tokens' && (
          <TokensTab key={current.id} organization={current} />
        )}
        {tab === 'activity' && (
          <ActivityTab key={current.id} organization={current} />
        )}
        {tab === 'danger' && (
          <DangerTab key={current.id} organization={current} />
        )}
      </>
    )
  }

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>{body}</Main>
    </>
  )
}
