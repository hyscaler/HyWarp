import type { ShortLink } from '@/api/types'
import { formatTimestamp } from '@/lib/format'
import { useLinkHistory } from '@/hooks/use-links'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'

/** Every version of a link, oldest first. */
export function LinkHistoryDialog({
  link,
  onClose,
}: {
  link: ShortLink
  onClose: () => void
}) {
  const { data, isPending, isError } = useLinkHistory(link.id)
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-3xl'>
        <DialogHeader>
          <DialogTitle>History of {link.slug}</DialogTitle>
          <DialogDescription>The link after each change.</DialogDescription>
        </DialogHeader>
        {isPending && <p className='text-sm'>Loading history...</p>}
        {isError && <p className='text-sm'>The history could not be loaded.</p>}
        {data && (
          <div className='max-h-96 overflow-auto rounded-md border'>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>#</TableHead>
                  <TableHead>Change</TableHead>
                  <TableHead>When</TableHead>
                  <TableHead>Slug</TableHead>
                  <TableHead>Destination</TableHead>
                  <TableHead>Title</TableHead>
                  <TableHead>Tags</TableHead>
                  <TableHead>Mobile only</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {data.items.map((v) => (
                  <TableRow key={v.version}>
                    <TableCell>{v.version}</TableCell>
                    <TableCell className='capitalize'>{v.change}</TableCell>
                    <TableCell className='text-nowrap'>
                      {formatTimestamp(v.changed_at)}
                    </TableCell>
                    <TableCell className='font-mono'>{v.slug}</TableCell>
                    <TableCell className='max-w-64 truncate'>
                      {v.target_url}
                    </TableCell>
                    <TableCell>{v.title}</TableCell>
                    <TableCell>{v.tags.join(', ')}</TableCell>
                    <TableCell>{v.mobile_only ? 'Yes' : 'No'}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        )}
      </DialogContent>
    </Dialog>
  )
}
