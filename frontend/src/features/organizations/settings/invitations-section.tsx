import { useState } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { Plus } from 'lucide-react'
import { toast } from 'sonner'
import type { Invitation, WorkspaceRole } from '@/api/types'
import { applyFieldErrors } from '@/lib/form-errors'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { grantableRoles } from '@/lib/permissions'
import { type InviteValues, inviteSchema } from '@/lib/validation'
import {
  useInvitations,
  useInvite,
  useRevokeInvitation,
} from '@/hooks/use-organizations'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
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

function InviteDialog({
  organizationId,
  role,
  onClose,
}: {
  organizationId: number
  role: WorkspaceRole
  onClose: () => void
}) {
  const invite = useInvite(organizationId)
  const form = useForm<InviteValues>({
    resolver: zodResolver(inviteSchema),
    defaultValues: { email: '', role: 'member' },
  })

  function onSubmit(data: InviteValues) {
    invite.mutate(data, {
      onSuccess: () => {
        toast.success(`${data.email} is invited.`)
        onClose()
      },
      onError: (error) => {
        if (applyFieldErrors(error, form.setError, ['email', 'role'])) return
        handleServerError(error)
      },
    })
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-lg'>
        <DialogHeader className='text-start'>
          <DialogTitle>Invite a member</DialogTitle>
          <DialogDescription>
            We email a link, valid for 7 days. Only the invited address can use
            it.
          </DialogDescription>
        </DialogHeader>
        <Form {...form}>
          <form
            id='invite-form'
            onSubmit={form.handleSubmit(onSubmit)}
            className='space-y-4'
          >
            <FormField
              control={form.control}
              name='email'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Email</FormLabel>
                  <FormControl>
                    <Input
                      type='email'
                      placeholder='name@example.com'
                      autoComplete='off'
                      autoFocus
                      {...field}
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='role'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Role</FormLabel>
                  <WorkspaceRoleSelect
                    roles={grantableRoles(role)}
                    value={field.value}
                    onChange={field.onChange}
                    label='Role'
                  />
                  <FormMessage />
                </FormItem>
              )}
            />
          </form>
        </Form>
        <DialogFooter>
          <Button variant='outline' onClick={onClose}>
            Cancel
          </Button>
          <Button type='submit' form='invite-form' disabled={invite.isPending}>
            Send invitation
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/** The open invitations, for Admins and Owners to send and revoke. */
export function InvitationsSection({
  organizationId,
  role,
}: {
  organizationId: number
  role: WorkspaceRole
}) {
  const invitations = useInvitations(organizationId, true)
  const revoke = useRevokeInvitation(organizationId)
  const [inviting, setInviting] = useState(false)
  const [revoking, setRevoking] = useState<Invitation | null>(null)
  const items = invitations.data?.items ?? []
  const [now] = useState(() => Date.now() / 1000)

  return (
    <section className='flex flex-col gap-2'>
      <div className='flex flex-wrap items-center justify-between gap-2'>
        <h2 className='text-lg font-semibold'>Invitations</h2>
        <Button size='sm' onClick={() => setInviting(true)}>
          <Plus /> Invite
        </Button>
      </div>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Email</TableHead>
              <TableHead>Role</TableHead>
              <TableHead>Sent</TableHead>
              <TableHead>Expires</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {(invitations.isPending ||
              invitations.isError ||
              items.length === 0) && (
              <TableRow>
                <TableCell
                  colSpan={5}
                  className='h-16 text-center text-muted-foreground'
                >
                  {invitations.isPending && 'Loading invitations...'}
                  {invitations.isError &&
                    'The invitations could not be loaded.'}
                  {invitations.isSuccess && 'No open invitations.'}
                </TableCell>
              </TableRow>
            )}
            {items.map((invitation) => (
              <TableRow key={invitation.id}>
                <TableCell className='font-medium'>
                  {invitation.email}
                </TableCell>
                <TableCell className='capitalize'>{invitation.role}</TableCell>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(invitation.created_at)}
                </TableCell>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(invitation.expires_at)}
                  {invitation.expires_at <= now && (
                    <span className='ms-1 text-xs text-muted-foreground'>
                      (expired)
                    </span>
                  )}
                </TableCell>
                <TableCell className='sticky-end text-end'>
                  {grantableRoles(role).includes(invitation.role) && (
                    <Button
                      variant='outline'
                      size='sm'
                      onClick={() => setRevoking(invitation)}
                    >
                      Revoke
                    </Button>
                  )}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
      {inviting && (
        <InviteDialog
          organizationId={organizationId}
          role={role}
          onClose={() => setInviting(false)}
        />
      )}
      {revoking && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && setRevoking(null)}
          title='Revoke invitation'
          desc={`Revoke the invitation of ${revoking.email}? Its link stops working.`}
          confirmText='Revoke'
          destructive
          isLoading={revoke.isPending}
          handleConfirm={() =>
            revoke.mutate(revoking.id, {
              onSuccess: () => {
                toast.success('Invitation revoked.')
                setRevoking(null)
              },
              onError: handleServerError,
            })
          }
        />
      )}
    </section>
  )
}
