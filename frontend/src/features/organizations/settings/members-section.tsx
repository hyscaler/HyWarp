import { useState } from 'react'
import { useNavigate } from '@tanstack/react-router'
import { toast } from 'sonner'
import type { Member, WorkspaceRole } from '@/api/types'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import {
  canChangeMember,
  canRemoveMember,
  grantableRoles,
} from '@/lib/permissions'
import {
  useMembers,
  useRemoveMember,
  useSetMemberRole,
} from '@/hooks/use-organizations'
import { useCurrentUser } from '@/hooks/use-session'
import { Button } from '@/components/ui/button'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { WorkspaceRoleSelect } from './role-select'

/** Who belongs to the organization; Admins and Owners change roles and remove. */
export function MembersSection({
  organizationId,
  role,
}: {
  organizationId: number
  role: WorkspaceRole
}) {
  const navigate = useNavigate()
  const me = useCurrentUser()
  const members = useMembers(organizationId)
  const setRole = useSetMemberRole(organizationId)
  const removeMember = useRemoveMember(organizationId)
  const [removing, setRemoving] = useState<Member | null>(null)
  const items = members.data?.items ?? []
  const leaving = removing !== null && removing.user_id === me?.id

  return (
    <section className='flex flex-col gap-2'>
      <h2 className='text-lg font-semibold'>Members</h2>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Email</TableHead>
              <TableHead>Role</TableHead>
              <TableHead>Joined</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {members.isPending && (
              <TableRow>
                <TableCell colSpan={5} className='h-16 text-center'>
                  Loading members...
                </TableCell>
              </TableRow>
            )}
            {members.isError && (
              <TableRow>
                <TableCell colSpan={5} className='h-16 text-center'>
                  The members could not be loaded.
                </TableCell>
              </TableRow>
            )}
            {items.map((member) => {
              const isSelf = member.user_id === me?.id
              return (
                <TableRow key={member.user_id}>
                  <TableCell className='font-medium'>
                    {member.name}
                    {isSelf && (
                      <span className='ms-1 text-xs text-muted-foreground'>
                        (you)
                      </span>
                    )}
                  </TableCell>
                  <TableCell>{member.email}</TableCell>
                  <TableCell>
                    {canChangeMember(role, member.role) ? (
                      <WorkspaceRoleSelect
                        roles={grantableRoles(role)}
                        value={member.role}
                        label={`Role of ${member.name}`}
                        disabled={setRole.isPending}
                        onChange={(next) =>
                          setRole.mutate(
                            { userId: member.user_id, role: next },
                            {
                              onSuccess: () =>
                                toast.success(`${member.name} is now ${next}.`),
                              onError: handleServerError,
                            }
                          )
                        }
                      />
                    ) : (
                      <span className='capitalize'>{member.role}</span>
                    )}
                  </TableCell>
                  <TableCell className='text-nowrap'>
                    {formatTimestamp(member.created_at)}
                  </TableCell>
                  <TableCell className='sticky-end text-end'>
                    {canRemoveMember(role, member.role, isSelf) && (
                      <Button
                        variant='outline'
                        size='sm'
                        onClick={() => setRemoving(member)}
                      >
                        {isSelf ? 'Leave' : 'Remove'}
                      </Button>
                    )}
                  </TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      </div>
      {removing && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && setRemoving(null)}
          title={leaving ? 'Leave organization' : 'Remove member'}
          desc={
            leaving
              ? 'Leave this organization? Your links stay with it, and you need a new invitation to come back.'
              : `Remove ${removing.name} (${removing.email})? Their links stay with the organization.`
          }
          confirmText={leaving ? 'Leave' : 'Remove'}
          destructive
          isLoading={removeMember.isPending}
          handleConfirm={() =>
            removeMember.mutate(removing.user_id, {
              onSuccess: () => {
                toast.success(
                  leaving ? 'You left the organization.' : 'Member removed.'
                )
                setRemoving(null)
                if (leaving) navigate({ to: '/organizations' })
              },
              onError: handleServerError,
            })
          }
        />
      )}
    </section>
  )
}
