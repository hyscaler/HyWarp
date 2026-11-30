import { useState } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { getRouteApi } from '@tanstack/react-router'
import { Copy, Plus } from 'lucide-react'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import type { Invitation, Workspace, WorkspaceRole } from '@/api/types'
import { sendStatusLabel } from '@/lib/activity'
import { applyFieldErrors } from '@/lib/form-errors'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { grantableRoles } from '@/lib/permissions'
import { type InviteValues, inviteSchema } from '@/lib/validation'
import {
  useInvitations,
  useInvite,
  useResendInvitation,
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
import { Pager } from '../components/pager'
import { WorkspaceRoleSelect } from './role-select'

const route = getRouteApi('/_authenticated/organization/')
const PER_PAGE = 20

/** An invitation whose link the server handed over instead of emailing it. */
type Handed = { email: string; link: string }

function InviteDialog({
  organizationId,
  role,
  onClose,
  onLink,
}: {
  organizationId: number
  role: WorkspaceRole
  onClose: () => void
  onLink: (handed: Handed) => void
}) {
  const invite = useInvite(organizationId)
  const form = useForm<InviteValues>({
    resolver: zodResolver(inviteSchema),
    defaultValues: { email: '', role: 'member' },
  })

  function onSubmit(data: InviteValues) {
    invite.mutate(data, {
      onSuccess: (made) => {
        onClose()
        if (made.link) onLink({ email: made.email, link: made.link })
        else toast.success(`An invitation is on its way to ${made.email}.`)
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
            The invitation works for 7 days, and only an account with this email
            can accept it. It goes by email; if this server sends no email, you
            get the link to pass on yourself.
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
            Invite
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/** Shows an invitation link once, to copy and pass on. */
function LinkDialog({
  handed,
  onClose,
}: {
  handed: Handed
  onClose: () => void
}) {
  function copy() {
    navigator.clipboard.writeText(handed.link).then(
      () => toast.success('Invitation link copied.'),
      () => toast.error('Copying is not allowed here. Select the link instead.')
    )
  }
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-lg'>
        <DialogHeader className='text-start'>
          <DialogTitle>Invitation link for {handed.email}</DialogTitle>
          <DialogDescription>
            This server sends no email, so pass this link on yourself. It is
            shown only now. If it gets lost, make a new link from the list of
            invitations, which ends this one.
          </DialogDescription>
        </DialogHeader>
        <div className='flex flex-wrap items-center gap-2'>
          <Input
            readOnly
            aria-label='Invitation link'
            value={handed.link}
            className='min-w-0 flex-1 font-mono text-xs'
            onFocus={(event) => event.target.select()}
          />
          <Button type='button' onClick={copy}>
            <Copy aria-hidden='true' /> Copy
          </Button>
        </div>
        <DialogFooter>
          <Button variant='outline' onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/** The open invitations, a page at a time, to send again or revoke. */
export function InvitationsTab({ organization }: { organization: Workspace }) {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const page = search.page ?? 1
  const invitations = useInvitations(organization.id, page, PER_PAGE, true)
  const resend = useResendInvitation(organization.id)
  const revoke = useRevokeInvitation(organization.id)
  const [inviting, setInviting] = useState(false)
  const [handed, setHanded] = useState<Handed | null>(null)
  const [revoking, setRevoking] = useState<Invitation | null>(null)
  const items = invitations.data?.items ?? []
  const [now] = useState(() => Date.now() / 1000)
  const role = organization.role

  function sendAgain(invitation: Invitation) {
    resend.mutate(invitation.id, {
      onSuccess: (sent) => {
        if (sent.link) setHanded({ email: sent.email, link: sent.link })
        else {
          toast.success(
            `A new invitation is on its way to ${sent.email}. The link sent before no longer works.`
          )
        }
      },
      onError: (error) =>
        hasStatus(error, 429)
          ? toast.error(
              'This invitation was sent several times just now. Wait a few minutes before sending it again.'
            )
          : handleServerError(error),
    })
  }

  let note: string | null = null
  if (invitations.isPending) note = 'Loading invitations...'
  else if (invitations.isError) note = 'The invitations could not be loaded.'
  else if (items.length === 0) {
    note = 'No open invitations. Invite someone to add them as a member.'
  }

  return (
    <section
      className='flex flex-col gap-3'
      aria-labelledby='invitations-heading'
    >
      <div className='flex flex-wrap items-center justify-between gap-2'>
        <h2 id='invitations-heading' className='text-lg font-semibold'>
          Open invitations
        </h2>
        <Button onClick={() => setInviting(true)}>
          <Plus aria-hidden='true' /> Invite
        </Button>
      </div>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Email</TableHead>
              <TableHead>Role</TableHead>
              <TableHead>Last sent</TableHead>
              <TableHead>Expires</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {note && (
              <TableRow>
                <TableCell
                  colSpan={5}
                  className='h-16 text-center text-muted-foreground'
                >
                  {note}
                </TableCell>
              </TableRow>
            )}
            {items.map((invitation) => {
              const mine = grantableRoles(role).includes(invitation.role)
              const byLink = invitation.send_status === 'link'
              return (
                <TableRow key={invitation.id}>
                  <TableCell className='font-medium'>
                    {invitation.email}
                  </TableCell>
                  <TableCell className='capitalize'>
                    {invitation.role}
                  </TableCell>
                  <TableCell>
                    <span className='text-nowrap'>
                      {formatTimestamp(
                        invitation.sent_at ?? invitation.created_at
                      )}
                    </span>
                    <span
                      className={
                        invitation.send_status === 'failed'
                          ? 'block text-xs font-medium text-destructive'
                          : 'block text-xs text-muted-foreground'
                      }
                    >
                      {sendStatusLabel(invitation.send_status)}
                      {invitation.send_status === 'failed' &&
                        ': the mail server refused it or could not be reached'}
                    </span>
                  </TableCell>
                  <TableCell className='text-nowrap'>
                    {formatTimestamp(invitation.expires_at)}
                    {invitation.expires_at <= now && (
                      <span className='ms-1 text-xs text-muted-foreground'>
                        (expired)
                      </span>
                    )}
                  </TableCell>
                  <TableCell className='sticky-end space-x-2 text-end text-nowrap'>
                    {mine && (
                      <>
                        <Button
                          variant='outline'
                          size='sm'
                          disabled={resend.isPending}
                          onClick={() => sendAgain(invitation)}
                        >
                          {byLink ? 'New link' : 'Resend'}
                          <span className='sr-only'>
                            {' '}
                            for {invitation.email}
                          </span>
                        </Button>
                        <Button
                          variant='outline'
                          size='sm'
                          onClick={() => setRevoking(invitation)}
                        >
                          Revoke
                          <span className='sr-only'>
                            {' '}
                            the invitation of {invitation.email}
                          </span>
                        </Button>
                      </>
                    )}
                  </TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      </div>
      {invitations.data && (
        <Pager
          label='Invitations'
          page={page}
          total={invitations.data.total}
          perPage={invitations.data.per_page}
          onPage={(next) =>
            navigate({ search: (prev) => ({ ...prev, page: next }) })
          }
        />
      )}
      {inviting && (
        <InviteDialog
          organizationId={organization.id}
          role={role}
          onClose={() => setInviting(false)}
          onLink={setHanded}
        />
      )}
      {handed && <LinkDialog handed={handed} onClose={() => setHanded(null)} />}
      {revoking && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && setRevoking(null)}
          title='Revoke invitation'
          desc={`Revoke the invitation of ${revoking.email} to ${organization.name}? Its link stops working.`}
          confirmText='Revoke'
          destructive
          isLoading={revoke.isPending}
          handleConfirm={() =>
            revoke.mutate(revoking.id, {
              onSuccess: () => {
                toast.success(`The invitation of ${revoking.email} is revoked.`)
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
