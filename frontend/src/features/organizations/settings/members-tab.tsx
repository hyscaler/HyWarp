import { useState } from 'react'
import { getRouteApi } from '@tanstack/react-router'
import { Search } from 'lucide-react'
import { toast } from 'sonner'
import type { Member, Workspace } from '@/api/types'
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
  const [removing, setRemoving] = useState<Member | null>(null)
  const items = members.data?.items ?? []
  const leaving = removing !== null && removing.user_id === me?.id
  const role = organization.role

  let note: string | null = null
  if (members.isPending) note = 'Loading members...'
  else if (members.isError) note = 'The members could not be loaded.'
  else if (items.length === 0) {
    note = q
      ? `No member's name or email contains "${q}". Clear the search to see everyone.`
      : 'No members on this page.'
  }

  return (
    <section className='flex flex-col gap-3' aria-labelledby='members-heading'>
      <h2 id='members-heading' className='sr-only'>
        Members
      </h2>
      <form
        role='search'
        className='flex w-full max-w-md gap-2'
        onSubmit={(event) => {
          event.preventDefault()
          navigate({
            search: (prev) => ({
              ...prev,
              q: query.trim() || undefined,
              page: undefined,
            }),
          })
        }}
      >
        <Input
          type='search'
          placeholder='Search names and emails'
          aria-label='Search members'
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <Button type='submit' variant='outline'>
          <Search aria-hidden='true' /> Search
        </Button>
      </form>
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
                        {!isSelf && (
                          <span className='sr-only'> {member.name}</span>
                        )}
                      </Button>
                    )}
                  </TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      </div>
      {members.data && (
        <Pager
          label='Members'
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
