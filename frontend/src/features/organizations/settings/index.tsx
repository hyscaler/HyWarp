import { useState } from 'react'
import { Link, useNavigate } from '@tanstack/react-router'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import { handleServerError } from '@/lib/handle-server-error'
import { canManageMembers, canManageOrganization } from '@/lib/permissions'
import {
  useDeleteOrganization,
  useOrganization,
} from '@/hooks/use-organizations'
import { Button } from '@/components/ui/button'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { NotFoundError } from '@/features/errors/not-found-error'
import { DetailsForm } from './details-form'
import { InvitationsSection } from './invitations-section'
import { MembersSection } from './members-section'

/** One organization: its name, members and invitations. */
export function OrganizationSettings({ id }: { id: number }) {
  const navigate = useNavigate()
  const organization = useOrganization(id)
  const remove = useDeleteOrganization()
  const [deleting, setDeleting] = useState(false)
  const org = organization.data

  if (!Number.isInteger(id) || hasStatus(organization.error, 404)) {
    return <NotFoundError />
  }

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        {organization.isPending && <p className='text-sm'>Loading...</p>}
        {organization.isError && (
          <p className='text-sm'>The organization could not be loaded.</p>
        )}
        {org && (
          <>
            <div className='flex flex-wrap items-end justify-between gap-2'>
              <div>
                <h1 className='text-2xl font-bold tracking-tight'>
                  {org.name}
                </h1>
                <p className='text-muted-foreground'>
                  You are <span className='capitalize'>{org.role}</span> here.
                </p>
              </div>
              <div className='flex flex-wrap gap-2'>
                <Button asChild variant='outline'>
                  <Link to='/links' search={{ workspace: org.id }}>
                    Links
                  </Link>
                </Button>
                {canManageOrganization(org.role) && (
                  <Button
                    variant='destructive'
                    onClick={() => setDeleting(true)}
                  >
                    Delete organization
                  </Button>
                )}
              </div>
            </div>
            <DetailsForm key={`${org.name}/${org.slug}`} organization={org} />
            <MembersSection organizationId={org.id} role={org.role} />
            {canManageMembers(org.role) && (
              <InvitationsSection organizationId={org.id} role={org.role} />
            )}
          </>
        )}
      </Main>
      {org && deleting && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && setDeleting(false)}
          title='Delete organization'
          desc={`Delete ${org.name}? Its links stop redirecting at once and its address is free for others. Members lose access until you restore it from the Organizations page.`}
          confirmText='Delete'
          destructive
          isLoading={remove.isPending}
          handleConfirm={() =>
            remove.mutate(org.id, {
              onSuccess: () => {
                toast.success('Organization deleted.')
                setDeleting(false)
                navigate({ to: '/organizations' })
              },
              onError: handleServerError,
            })
          }
        />
      )}
    </>
  )
}
