import { toast } from 'sonner'
import { handleServerError } from '@/lib/handle-server-error'
import {
  useAppointOwner,
  useOwnerlessOrganizations,
} from '@/hooks/use-ownerless-organizations'
import { Button } from '@/components/ui/button'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'

/**
 * Organizations whose last owner's account was deleted with only viewers
 * left: a site admin makes one of the members owner. Hidden when there
 * are none.
 */
export function OwnerlessOrganizations() {
  const { data } = useOwnerlessOrganizations()
  const appoint = useAppointOwner()
  if (!data || data.items.length === 0) return null

  return (
    <section className='flex flex-col gap-2'>
      <h2 className='text-lg font-semibold'>Organizations without an owner</h2>
      <p className='text-sm text-muted-foreground'>
        Their last owner&apos;s account was deleted. Make one of the members the
        owner; they manage the organization from then on.
      </p>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Organization</TableHead>
              <TableHead>Member</TableHead>
              <TableHead>Role</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {data.items.flatMap((organization) =>
              organization.members.map((member) => (
                <TableRow key={`${organization.id}-${member.user_id}`}>
                  <TableCell className='font-medium'>
                    {organization.name}
                  </TableCell>
                  <TableCell>
                    {member.name}{' '}
                    <span className='text-muted-foreground'>
                      ({member.email})
                    </span>
                  </TableCell>
                  <TableCell className='capitalize'>{member.role}</TableCell>
                  <TableCell className='sticky-end text-end'>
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
                    </Button>
                  </TableCell>
                </TableRow>
              ))
            )}
          </TableBody>
        </Table>
      </div>
    </section>
  )
}
