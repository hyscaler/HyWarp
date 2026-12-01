import { useState } from 'react'
import { getRouteApi, Link } from '@tanstack/react-router'
import { Plus } from 'lucide-react'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import type { Workspace } from '@/api/types'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { canEditProfile } from '@/lib/permissions'
import { cn } from '@/lib/utils'
import {
  useDeletedOrganizations,
  useRestoreOrganization,
} from '@/hooks/use-organizations'
import { useWorkspace } from '@/hooks/use-workspace'
import { Button } from '@/components/ui/button'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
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
    <section className='flex flex-col gap-2'>
      <h2 className='text-lg font-semibold'>Deleted organizations</h2>
      <p className='text-sm text-muted-foreground'>
        Restoring one brings back its links, members and address.
      </p>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Address</TableHead>
              <TableHead>Deleted</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {items.map((org) => (
              <TableRow key={org.id}>
                <TableCell className='font-medium'>{org.name}</TableCell>
                <TableCell className='font-mono'>{org.slug}</TableCell>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(org.deleted_at)}
                </TableCell>
                <TableCell className='sticky-end text-end'>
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
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    </section>
  )
}

/** What the Organization page shows while Personal is the workspace. */
function PersonalWorkspace() {
  const [creating, setCreating] = useState(false)
  return (
    <>
      <div className='max-w-2xl space-y-3'>
        <h1 className='text-2xl font-bold tracking-tight'>Personal</h1>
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
            <h1 className='truncate text-2xl font-bold tracking-tight'>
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
