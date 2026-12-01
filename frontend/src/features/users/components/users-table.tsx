import { MoreHorizontal } from 'lucide-react'
import type { Page, User } from '@/api/types'
import { useCurrentUser } from '@/hooks/use-session'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { ListPager } from '@/components/list/list-pager'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListMessage,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { RelativeTime } from '@/components/relative-time'

type UsersTableProps = {
  page: Page<User> | undefined
  isPending: boolean
  isError: boolean
  onPageChange: (page: number) => void
  onEdit: (user: User) => void
  onDelete: (user: User) => void
  onHistory: (user: User) => void
}

const COLUMNS = 5

export function UsersTable({
  page,
  isPending,
  isError,
  onPageChange,
  onEdit,
  onDelete,
  onHistory,
}: UsersTableProps) {
  const me = useCurrentUser()

  let body: React.ReactNode
  if (isPending) {
    body = <ListMessage columns={COLUMNS}>Loading users...</ListMessage>
  } else if (isError || !page) {
    body = (
      <ListMessage columns={COLUMNS}>
        The users could not be loaded. Reload the page to try again.
      </ListMessage>
    )
  } else if (page.items.length === 0) {
    body = <ListMessage columns={COLUMNS}>No users on this page.</ListMessage>
  } else {
    body = page.items.map((user) => (
      <ListRow key={user.id}>
        <ListCell kind='primary'>
          <div className='font-medium'>
            {user.name}
            {user.id === me?.id && (
              <span className='ms-2 text-xs font-normal text-muted-foreground'>
                (you)
              </span>
            )}
          </div>
          <div className='text-sm wrap-anywhere text-muted-foreground'>
            {user.email}
          </div>
        </ListCell>
        <ListCell label='Role'>
          <Badge
            variant={user.role === 'admin' ? 'default' : 'secondary'}
            className='capitalize'
          >
            {user.role === 'admin' ? 'Site admin' : 'Member'}
          </Badge>
        </ListCell>
        <ListCell label='Status'>
          {user.disabled ? (
            <Badge variant='destructive'>Disabled</Badge>
          ) : (
            <span className='text-sm'>Active</span>
          )}
          {user.totp_enabled && (
            <span className='ms-2 text-xs text-muted-foreground'>
              Two-factor on
            </span>
          )}
        </ListCell>
        <ListCell label='Last sign-in'>
          <RelativeTime seconds={user.last_login_at} />
        </ListCell>
        <ListCell kind='actions'>
          <DropdownMenu modal={false}>
            <DropdownMenuTrigger asChild>
              <Button
                variant='ghost'
                size='icon'
                className='size-8 pointer-coarse:size-11'
              >
                <MoreHorizontal aria-hidden='true' />
                <span className='sr-only'>Actions for {user.name}</span>
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align='end'>
              <DropdownMenuItem onClick={() => onEdit(user)}>
                Edit
              </DropdownMenuItem>
              <DropdownMenuItem onClick={() => onHistory(user)}>
                History
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem
                variant='destructive'
                disabled={user.id === me?.id}
                onClick={() => onDelete(user)}
              >
                Delete
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </ListCell>
      </ListRow>
    ))
  }

  return (
    <div className='flex flex-col gap-3'>
      <ListTable caption='Users'>
        <ListHeader>
          <ListHead>User</ListHead>
          <ListHead>Role</ListHead>
          <ListHead>Status</ListHead>
          <ListHead>Last sign-in</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>{body}</ListBody>
      </ListTable>
      {page && (
        <ListPager
          label='Users'
          noun={['user', 'users']}
          page={page.page}
          total={page.total}
          perPage={page.per_page}
          onPage={onPageChange}
        />
      )}
    </div>
  )
}
