import { useState } from 'react'
import { Link } from '@tanstack/react-router'
import { Plus } from 'lucide-react'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { useWorkspaces } from '@/hooks/use-links'
import {
  useDeletedOrganizations,
  useRestoreOrganization,
} from '@/hooks/use-organizations'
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
import { OrganizationDialog } from './components/organization-dialog'

/** The organizations the user belongs to, and the ones they deleted. */
export function Organizations() {
  const workspaces = useWorkspaces()
  const deleted = useDeletedOrganizations()
  const restore = useRestoreOrganization()
  const [creating, setCreating] = useState(false)
  const organizations = (workspaces.data?.items ?? []).filter(
    (w) => w.kind === 'organization'
  )
  const deletedItems = deleted.data?.items ?? []

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        <div className='flex flex-wrap items-end justify-between gap-2'>
          <div>
            <h1 className='text-2xl font-bold tracking-tight'>Organizations</h1>
            <p className='text-muted-foreground'>
              Share links with a team. Joining an existing organization is by
              invitation only.
            </p>
          </div>
          <Button onClick={() => setCreating(true)}>
            <Plus /> New organization
          </Button>
        </div>
        {workspaces.isError && (
          <p className='text-sm'>Your organizations could not be loaded.</p>
        )}
        <div className='overflow-x-auto rounded-md border'>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Name</TableHead>
                <TableHead>Address</TableHead>
                <TableHead>Your role</TableHead>
                <TableHead>Created</TableHead>
                <TableHead className='sticky-end'>
                  <span className='sr-only'>Actions</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {organizations.length === 0 && (
                <TableRow>
                  <TableCell
                    colSpan={5}
                    className='h-24 text-center text-muted-foreground'
                  >
                    {workspaces.isPending
                      ? 'Loading organizations...'
                      : 'You belong to no organization yet.'}
                  </TableCell>
                </TableRow>
              )}
              {organizations.map((org) => (
                <TableRow key={org.id}>
                  <TableCell className='font-medium'>{org.name}</TableCell>
                  <TableCell className='font-mono'>{org.slug}</TableCell>
                  <TableCell className='capitalize'>{org.role}</TableCell>
                  <TableCell className='text-nowrap'>
                    {formatTimestamp(org.created_at)}
                  </TableCell>
                  <TableCell className='sticky-end space-x-2 text-end text-nowrap'>
                    <Button asChild variant='outline' size='sm'>
                      <Link to='/links' search={{ workspace: org.id }}>
                        Links
                      </Link>
                    </Button>
                    <Button asChild variant='outline' size='sm'>
                      <Link
                        to='/organizations/$id'
                        params={{ id: String(org.id) }}
                      >
                        Settings
                      </Link>
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
        {deletedItems.length > 0 && (
          <section className='flex flex-col gap-2'>
            <h2 className='text-lg font-semibold'>Deleted organizations</h2>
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
                  {deletedItems.map((org) => (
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
                              onSuccess: () =>
                                toast.success(`${org.name} is restored.`),
                              onError: (error) =>
                                hasStatus(error, 409)
                                  ? toast.error(
                                      `Another organization uses ${org.slug} now. Rename that one first.`
                                    )
                                  : handleServerError(error),
                            })
                          }
                        >
                          Restore
                        </Button>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>
          </section>
        )}
      </Main>
      {creating && <OrganizationDialog onClose={() => setCreating(false)} />}
    </>
  )
}
