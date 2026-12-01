import { toast } from 'sonner'
import { handleServerError } from '@/lib/handle-server-error'
import {
  useAppointOwner,
  useOwnerlessOrganizations,
} from '@/hooks/use-ownerless-organizations'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListRow,
  ListTable,
} from '@/components/list/list-table'

/**
 * Organizations whose last owner's account was deleted with only viewers
 * left: a site admin makes one of the members owner. Hidden when there
 * are none, and first on the page when there are: it needs doing.
 */
export function OwnerlessOrganizations() {
  const { data } = useOwnerlessOrganizations()
  const appoint = useAppointOwner()
  if (!data || data.items.length === 0) return null

  return (
    <section className='flex flex-col gap-3' aria-labelledby='ownerless'>
      <Alert>
        <AlertTitle id='ownerless'>Organizations without an owner</AlertTitle>
        <AlertDescription>
          Their last owner&apos;s account was deleted. Make one of the members
          the owner; they manage the organization from then on.
        </AlertDescription>
      </Alert>
      <ListTable caption='Members of organizations without an owner'>
        <ListHeader>
          <ListHead>Member</ListHead>
          <ListHead>Organization</ListHead>
          <ListHead>Role</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>
          {data.items.flatMap((organization) =>
            organization.members.map((member) => (
              <ListRow key={`${organization.id}-${member.user_id}`}>
                <ListCell kind='primary'>
                  <div className='font-medium'>{member.name}</div>
                  <div className='text-sm wrap-anywhere text-muted-foreground'>
                    {member.email}
                  </div>
                </ListCell>
                <ListCell label='Organization'>{organization.name}</ListCell>
                <ListCell label='Role' className='capitalize'>
                  {member.role}
                </ListCell>
                <ListCell kind='actions'>
                  <Button
                    variant='outline'
                    size='sm'
                    disabled={appoint.isPending}
                    onClick={() =>
                      appoint.mutate(
                        { id: organization.id, userId: member.user_id },
                        {
                          onSuccess: () =>
                            toast.success(
                              `${member.name} owns ${organization.name} now.`
                            ),
                          onError: handleServerError,
                        }
                      )
                    }
                  >
                    Make owner
                    <span className='sr-only'> of {organization.name}</span>
                  </Button>
                </ListCell>
              </ListRow>
            ))
          )}
        </ListBody>
      </ListTable>
    </section>
  )
}
