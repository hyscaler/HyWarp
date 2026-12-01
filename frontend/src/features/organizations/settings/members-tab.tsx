import { useEffect, useState } from 'react'
import { getRouteApi } from '@tanstack/react-router'
import { MoreHorizontal } from 'lucide-react'
import { toast } from 'sonner'
import type { Member, Workspace } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import {
  canChangeMember,
  canRemoveMember,
  grantableRoles,
} from '@/lib/permissions'
import { useDebouncedValue } from '@/hooks/use-debounced-value'
import {
  useMembers,
  useRemoveMember,
  useSetMemberRole,
} from '@/hooks/use-organizations'
import { useCurrentUser } from '@/hooks/use-session'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { ConfirmDialog } from '@/components/confirm-dialog'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListMessage,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { ListToolbar, SearchField } from '@/components/list/list-toolbar'
import { RelativeTime } from '@/components/relative-time'
import { Pager } from '../components/pager'
import { WorkspaceRoleSelect } from './role-select'

const route = getRouteApi('/_authenticated/organization/')
const PER_PAGE = 20
const COLUMNS = 4

/** Who belongs to the organization, a page at a time; admins and owners change roles and remove. */
export function MembersTab({ organization }: { organization: Workspace }) {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const me = useCurrentUser()
  const q = search.q ?? ''
  const page = search.page ?? 1
  const members = useMembers(organization.id, q, page, PER_PAGE)
  const setRole = useSetMemberRole(organization.id)
  const removeMember = useRemoveMember(organization.id)
  const [query, setQuery] = useState(q)
  const settled = useDebouncedValue(query).trim()
  useEffect(() => {
    if (settled !== q) {
      navigate({
        search: (prev) => ({
          ...prev,
          q: settled || undefined,
          page: undefined,
        }),
        replace: true,
      })
    }
  }, [settled, q, navigate])
  const [removing, setRemoving] = useState<Member | null>(null)
  const items = members.data?.items ?? []
  const leaving = removing !== null && removing.user_id === me?.id
  const role = organization.role

  let note: string | null = null
  if (members.isPending) note = 'Loading members...'
  else if (members.isError) {
    note = 'The members could not be loaded. Reload the page to try again.'
  } else if (items.length === 0) {
    note = q
      ? `No member's name or email contains "${q}". Clear the search to see everyone.`
      : 'No members on this page.'
  }

  return (
    <section className='flex flex-col gap-4' aria-labelledby='members-heading'>
      <h2 id='members-heading' className='sr-only'>
        Members
      </h2>
      <ListToolbar
        search={
          <SearchField
            value={query}
            onChange={setQuery}
            label='Search members'
            placeholder='Search names and emails'
          />
        }
      />
      <ListTable caption={`Members of ${organization.name}`}>
        <ListHeader>
          <ListHead>Member</ListHead>
          <ListHead>Role</ListHead>
          <ListHead>Joined</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>
          {note && <ListMessage columns={COLUMNS}>{note}</ListMessage>}
          {items.map((member) => {
            const isSelf = member.user_id === me?.id
            const removable = canRemoveMember(role, member.role, isSelf)
            return (
              <ListRow key={member.user_id}>
                <ListCell kind='primary'>
                  <div className='flex items-center gap-3'>
                    <span
                      aria-hidden='true'
                      className='hidden size-9 shrink-0 items-center justify-center rounded-full bg-secondary text-sm font-medium text-secondary-foreground uppercase sm:flex'
                    >
                      {member.name.trim().charAt(0) || member.email.charAt(0)}
                    </span>
                    <div className='min-w-0'>
                      <div className='font-medium'>
                        {member.name}
                        {isSelf && (
                          <span className='ms-1 text-xs font-normal text-muted-foreground'>
                            (you)
                          </span>
                        )}
                      </div>
                      <div className='text-sm wrap-anywhere text-muted-foreground'>
                        {member.email}
                      </div>
                    </div>
                  </div>
                </ListCell>
                <ListCell label='Role'>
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
                </ListCell>
                <ListCell label='Joined'>
                  <RelativeTime seconds={member.created_at} />
                </ListCell>
                <ListCell kind='actions'>
                  {removable && (
                    <DropdownMenu modal={false}>
                      <DropdownMenuTrigger asChild>
                        <Button
                          variant='ghost'
                          size='icon'
                          className='size-8 pointer-coarse:size-11'
                        >
                          <MoreHorizontal aria-hidden='true' />
                          <span className='sr-only'>
                            Actions for {member.name}
                          </span>
                        </Button>
                      </DropdownMenuTrigger>
                      <DropdownMenuContent align='end'>
                        <DropdownMenuItem
                          variant='destructive'
                          onClick={() => setRemoving(member)}
                        >
                          {isSelf ? 'Leave the organization' : 'Remove'}
                        </DropdownMenuItem>
                      </DropdownMenuContent>
                    </DropdownMenu>
                  )}
                </ListCell>
              </ListRow>
            )
          })}
        </ListBody>
      </ListTable>
      {members.data && (
        <Pager
          label='Members'
          noun={['member', 'members']}
          page={page}
          total={members.data.total}
          perPage={members.data.per_page}
          onPage={(next) =>
            navigate({ search: (prev) => ({ ...prev, page: next }) })
          }
        />
      )}
      {removing && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && setRemoving(null)}
          title={leaving ? 'Leave organization' : 'Remove member'}
          desc={
            leaving
              ? `Leave ${organization.name}? Your links stay with it, and you need a new invitation to come back.`
              : `Remove ${removing.name} (${removing.email}) from ${organization.name}? Their links stay with the organization.`
          }
          confirmText={leaving ? 'Leave' : 'Remove'}
          destructive
          isLoading={removeMember.isPending}
          handleConfirm={() =>
            removeMember.mutate(removing.user_id, {
              onSuccess: () => {
                toast.success(
                  leaving
                    ? `You left ${organization.name}.`
                    : `${removing.name} is removed.`
                )
                setRemoving(null)
                if (leaving) navigate({ search: {} })
              },
              onError: handleServerError,
            })
          }
        />
      )}
    </section>
  )
}
