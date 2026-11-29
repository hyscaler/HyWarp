import { ChevronLeft, ChevronRight, MoreHorizontal } from 'lucide-react'
import type { Page, User } from '@/api/types'
import { formatTimestamp } from '@/lib/format'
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
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'

type UsersTableProps = {
  page: Page<User> | undefined
  isPending: boolean
  isError: boolean
  onPageChange: (page: number) => void
  onEdit: (user: User) => void
  onDelete: (user: User) => void
  onHistory: (user: User) => void
}

const COLUMNS = 6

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
  const totalPages = page
    ? Math.max(1, Math.ceil(page.total / page.per_page))
    : 1

  let body: React.ReactNode
  if (isPending) {
    body = <MessageRow>Loading users...</MessageRow>
  } else if (isError || !page) {
    body = <MessageRow>The users could not be loaded.</MessageRow>
  } else if (page.items.length === 0) {
    body = <MessageRow>No users.</MessageRow>
  } else {
    body = page.items.map((user) => (
      <TableRow key={user.id}>
        <TableCell className='font-medium'>
          {user.name}
          {user.id === me?.id && (
            <span className='ms-2 text-xs text-muted-foreground'>(you)</span>
          )}
        </TableCell>
        <TableCell>{user.email}</TableCell>
        <TableCell>
          <Badge
            variant={user.role === 'admin' ? 'default' : 'secondary'}
            className='capitalize'
          >
            {user.role}
          </Badge>
        </TableCell>
        <TableCell>
          {user.disabled ? (
            <Badge variant='destructive'>Disabled</Badge>
          ) : (
            <Badge variant='outline'>Active</Badge>
          )}
        </TableCell>
        <TableCell className='text-nowrap'>
          {formatTimestamp(user.last_login_at)}
        </TableCell>
        <TableCell className='sticky-end text-end'>
          <DropdownMenu modal={false}>
            <DropdownMenuTrigger asChild>
              <Button variant='ghost' size='icon' className='size-8'>
                <MoreHorizontal />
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
        </TableCell>
      </TableRow>
    ))
  }

  return (
    <div className='flex flex-1 flex-col gap-4'>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Email</TableHead>
              <TableHead>Role</TableHead>
              <TableHead>Status</TableHead>
              <TableHead>Last sign-in</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>{body}</TableBody>
        </Table>
      </div>
      {page && (
        <div className='flex items-center justify-between text-sm'>
          <span className='text-muted-foreground'>
            {page.total} {page.total === 1 ? 'user' : 'users'}
          </span>
          <div className='flex items-center gap-2'>
            <span>
              Page {page.page} of {totalPages}
            </span>
            <Button
              variant='outline'
              size='icon'
              className='size-8'
              disabled={page.page <= 1}
              onClick={() => onPageChange(page.page - 1)}
            >
              <ChevronLeft />
              <span className='sr-only'>Previous page</span>
            </Button>
            <Button
              variant='outline'
              size='icon'
              className='size-8'
              disabled={page.page >= totalPages}
              onClick={() => onPageChange(page.page + 1)}
            >
              <ChevronRight />
              <span className='sr-only'>Next page</span>
            </Button>
          </div>
        </div>
      )}
    </div>
  )
}

function MessageRow({ children }: { children: React.ReactNode }) {
  return (
    <TableRow>
      <TableCell colSpan={COLUMNS} className='h-24 text-center'>
        {children}
      </TableCell>
    </TableRow>
  )
}
