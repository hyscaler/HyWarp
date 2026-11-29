import { useState } from 'react'
import { toast } from 'sonner'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { useDeletedUsers, useRestoreUser } from '@/hooks/use-deleted-users'
import { Button } from '@/components/ui/button'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'

const PER_PAGE = 10

/** Deleted users, newest first, each with a way back. */
export function DeletedUsers() {
  const [page, setPage] = useState(1)
  const { data } = useDeletedUsers(page, PER_PAGE)
  const restore = useRestoreUser()
  if (!data || data.total === 0) return null
  const pages = Math.max(1, Math.ceil(data.total / data.per_page))

  return (
    <section className='flex flex-col gap-2'>
      <h2 className='text-lg font-semibold'>Deleted users</h2>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Email</TableHead>
              <TableHead>Deleted</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {data.items.map(({ user, deleted_at }) => (
              <TableRow key={user.id}>
                <TableCell className='font-medium'>{user.name}</TableCell>
                <TableCell>{user.email}</TableCell>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(deleted_at)}
                </TableCell>
                <TableCell className='sticky-end text-end'>
                  <Button
                    variant='outline'
                    size='sm'
                    disabled={restore.isPending}
                    onClick={() =>
                      restore.mutate(user.id, {
                        onSuccess: () =>
                          toast.success(`${user.name} is restored.`),
                        onError: handleServerError,
                      })
                    }
                  >
                    Restore
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
      {pages > 1 && (
        <div className='flex items-center justify-end gap-2 text-sm'>
          <Button
            variant='outline'
            size='sm'
            disabled={page <= 1}
            onClick={() => setPage(page - 1)}
          >
            Previous
          </Button>
          <span>
            Page {page} of {pages}
          </span>
          <Button
            variant='outline'
            size='sm'
            disabled={page >= pages}
            onClick={() => setPage(page + 1)}
          >
            Next
          </Button>
        </div>
      )}
    </section>
  )
}
