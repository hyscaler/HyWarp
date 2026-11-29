import { useState } from 'react'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { useDeletedLinks, useRestoreLink } from '@/hooks/use-links'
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

/** A workspace's deleted links, for its admins and owners to restore. */
export function DeletedLinks({
  workspaceId,
  visible,
}: {
  workspaceId: number
  visible: boolean
}) {
  const [page, setPage] = useState(1)
  const { data } = useDeletedLinks(workspaceId, page, PER_PAGE, visible)
  const restore = useRestoreLink()
  if (!visible || !data || data.total === 0) return null
  const pages = Math.max(1, Math.ceil(data.total / data.per_page))

  return (
    <section className='flex flex-col gap-2'>
      <h2 className='text-lg font-semibold'>Deleted links</h2>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Slug</TableHead>
              <TableHead>Destination</TableHead>
              <TableHead>Deleted</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {data.items.map((link) => (
              <TableRow key={link.id}>
                <TableCell className='font-mono font-medium'>
                  {link.slug}
                </TableCell>
                <TableCell className='max-w-80 truncate'>
                  {link.target_url}
                </TableCell>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(link.deleted_at)}
                </TableCell>
                <TableCell className='sticky-end text-end'>
                  <Button
                    variant='outline'
                    size='sm'
                    disabled={restore.isPending}
                    onClick={() =>
                      restore.mutate(link.id, {
                        onSuccess: () =>
                          toast.success(`${link.slug} is restored.`),
                        onError: (error) =>
                          hasStatus(error, 409)
                            ? toast.error(
                                `Another link uses ${link.slug} now. Rename that one first.`
                              )
                            : handleServerError(error),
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
