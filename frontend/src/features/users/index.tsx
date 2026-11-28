import { useState } from 'react'
import { getRouteApi } from '@tanstack/react-router'
import { UserPlus } from 'lucide-react'
import type { User } from '@/api/types'
import { useUsers } from '@/hooks/use-users'
import { Button } from '@/components/ui/button'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { DeletedUsers } from './components/deleted-users'
import { OwnerlessOrganizations } from './components/ownerless-organizations'
import { UserCreateDialog } from './components/user-create-dialog'
import { UserDeleteDialog } from './components/user-delete-dialog'
import { UserEditDialog } from './components/user-edit-dialog'
import { UserHistoryDialog } from './components/user-history-dialog'
import { UsersTable } from './components/users-table'

const route = getRouteApi('/_authenticated/users/')
const PER_PAGE = 20

type DialogState =
  | { kind: 'create' }
  | { kind: 'edit'; user: User }
  | { kind: 'delete'; user: User }
  | { kind: 'history'; user: User }
  | null

export function Users() {
  const { page = 1 } = route.useSearch()
  const navigate = route.useNavigate()
  const { data, isPending, isError } = useUsers(page, PER_PAGE)
  const [dialog, setDialog] = useState<DialogState>(null)
  const close = () => setDialog(null)

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        <div className='flex flex-wrap items-end justify-between gap-2'>
          <div>
            <h2 className='text-2xl font-bold tracking-tight'>Users</h2>
            <p className='text-muted-foreground'>
              Create accounts, change roles and disable access.
            </p>
          </div>
          <Button onClick={() => setDialog({ kind: 'create' })}>
            <UserPlus /> Add user
          </Button>
        </div>
        <UsersTable
          page={data}
          isPending={isPending}
          isError={isError}
          onPageChange={(next) => navigate({ search: { page: next } })}
          onEdit={(user) => setDialog({ kind: 'edit', user })}
          onDelete={(user) => setDialog({ kind: 'delete', user })}
          onHistory={(user) => setDialog({ kind: 'history', user })}
        />
        <OwnerlessOrganizations />
        <DeletedUsers />
      </Main>

      <UserCreateDialog open={dialog?.kind === 'create'} onClose={close} />
      {dialog?.kind === 'edit' && (
        <UserEditDialog user={dialog.user} onClose={close} />
      )}
      {dialog?.kind === 'delete' && (
        <UserDeleteDialog user={dialog.user} onClose={close} />
      )}
      {dialog?.kind === 'history' && (
        <UserHistoryDialog user={dialog.user} onClose={close} />
      )}
    </>
  )
}
