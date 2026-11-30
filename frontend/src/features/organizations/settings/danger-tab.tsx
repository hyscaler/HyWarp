import { useState } from 'react'
import { getRouteApi } from '@tanstack/react-router'
import { toast } from 'sonner'
import type { Member, Workspace } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import { canManageOrganization } from '@/lib/permissions'
import {
  useDeleteOrganization,
  useMembers,
  useRemoveMember,
  useTransferOwnership,
} from '@/hooks/use-organizations'
import { useCurrentUser } from '@/hooks/use-session'
import { Button } from '@/components/ui/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { ConfirmDialog } from '@/components/confirm-dialog'

const route = getRouteApi('/_authenticated/organization/')

/** The members a transfer can go to: the first hundred, by role then name. */
const CANDIDATES = 100

type Asking = 'transfer' | 'leave' | 'delete' | null

function Action({
  title,
  children,
}: {
  title: string
  children: React.ReactNode
}) {
  return (
    <div className='flex flex-col gap-3 p-4'>
      <h3 className='font-semibold'>{title}</h3>
      {children}
    </div>
  )
}

/** Transfer ownership, leave, delete: each asks first and names what it ends. */
export function DangerTab({ organization }: { organization: Workspace }) {
  const navigate = route.useNavigate()
  const me = useCurrentUser()
  const owner = canManageOrganization(organization.role)
  const members = useMembers(organization.id, '', 1, CANDIDATES)
  const transfer = useTransferOwnership(organization.id)
  const leave = useRemoveMember(organization.id)
  const remove = useDeleteOrganization()
  const [asking, setAsking] = useState<Asking>(null)
  const [heirId, setHeirId] = useState('')
  const others = (members.data?.items ?? []).filter(
    (member) => member.user_id !== me?.id
  )
  const heir: Member | undefined = others.find(
    (member) => String(member.user_id) === heirId
  )
  const close = () => setAsking(null)
  const name = organization.name

  return (
    <section className='flex flex-col gap-3' aria-labelledby='danger-heading'>
      <h2 id='danger-heading' className='text-lg font-semibold'>
        Danger zone
      </h2>
      <div className='max-w-2xl divide-y rounded-md border border-destructive/50'>
        {owner && (
          <Action title='Transfer ownership'>
            <p className='text-sm text-muted-foreground'>
              Make another member the owner. You become an admin, and only an
              owner can make you an owner again.
            </p>
            {others.length === 0 ? (
              <p className='text-sm'>
                {members.isPending
                  ? 'Loading members...'
                  : 'There is nobody to transfer to yet. Invite a member first.'}
              </p>
            ) : (
              <div className='flex flex-wrap items-center gap-2'>
                <Select value={heirId} onValueChange={setHeirId}>
                  <SelectTrigger
                    className='w-full sm:w-72'
                    aria-label='New owner'
                  >
                    <SelectValue placeholder='Choose a member' />
                  </SelectTrigger>
                  <SelectContent>
                    {others.map((member) => (
                      <SelectItem
                        key={member.user_id}
                        value={String(member.user_id)}
                      >
                        {member.name} ({member.email})
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Button
                  variant='destructive'
                  disabled={!heir}
                  onClick={() => setAsking('transfer')}
                >
                  Transfer ownership
                </Button>
              </div>
            )}
          </Action>
        )}
        <Action title='Leave organization'>
          <p className='text-sm text-muted-foreground'>
            Your links stay with {name}. You need a new invitation to come back.
            {owner &&
              ' The last owner cannot leave: transfer ownership or delete the organization.'}
          </p>
          <Button
            variant='destructive'
            className='w-fit'
            onClick={() => setAsking('leave')}
          >
            Leave {name}
          </Button>
        </Action>
        {owner && (
          <Action title='Delete organization'>
            <p className='text-sm text-muted-foreground'>
              Its links stop redirecting at once, its members lose access and
              its address is free for others. An owner can restore it later from
              the Organization page of Personal.
            </p>
            <Button
              variant='destructive'
              className='w-fit'
              onClick={() => setAsking('delete')}
            >
              Delete {name}
            </Button>
          </Action>
        )}
      </div>

      {asking === 'transfer' && heir && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && close()}
          title='Transfer ownership'
          desc={`Make ${heir.name} (${heir.email}) the owner of ${name}? You become an admin and can no longer rename, delete or transfer it.`}
          confirmText='Transfer ownership'
          destructive
          isLoading={transfer.isPending}
          handleConfirm={() =>
            transfer.mutate(heir.user_id, {
              onSuccess: () => {
                toast.success(`${heir.name} is now the owner of ${name}.`)
                close()
                navigate({ search: {} })
              },
              onError: handleServerError,
            })
          }
        />
      )}
      {asking === 'leave' && me && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && close()}
          title='Leave organization'
          desc={`Leave ${name}? Your links stay with it, and you need a new invitation to come back.`}
          confirmText={`Leave ${name}`}
          destructive
          isLoading={leave.isPending}
          handleConfirm={() =>
            leave.mutate(me.id, {
              onSuccess: () => {
                toast.success(`You left ${name}.`)
                close()
                navigate({ search: {} })
              },
              onError: handleServerError,
            })
          }
        />
      )}
      {asking === 'delete' && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && close()}
          title='Delete organization'
          desc={`Delete ${name}? Its links stop redirecting at once and its address is free for others. Members lose access until an owner restores it.`}
          confirmText={`Delete ${name}`}
          destructive
          isLoading={remove.isPending}
          handleConfirm={() =>
            remove.mutate(organization.id, {
              onSuccess: () => {
                toast.success(`${name} is deleted.`)
                close()
                navigate({ search: {} })
              },
              onError: handleServerError,
            })
          }
        />
      )}
    </section>
  )
}
