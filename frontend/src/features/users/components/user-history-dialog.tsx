import type { User } from '@/api/types'
import { formatTimestamp } from '@/lib/format'
import { useUserHistory } from '@/hooks/use-user-history'
import { Badge } from '@/components/ui/badge'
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

type Props = { user: User; onClose: () => void }

/** Every version of a user, oldest first. */
export function UserHistoryDialog({ user, onClose }: Props) {
  const { data, isPending, isError } = useUserHistory(user.id)
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-3xl'>
        <DialogHeader>
          <DialogTitle>History of {user.name}</DialogTitle>
          <DialogDescription>
            The account after each change. Passwords and secrets are never kept.
          </DialogDescription>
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
                  <TableHead>By</TableHead>
                  <TableHead>Name</TableHead>
                  <TableHead>Email</TableHead>
                  <TableHead>Role</TableHead>
                  <TableHead>Status</TableHead>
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
                    <TableCell>{v.changed_by ?? 'System'}</TableCell>
                    <TableCell>{v.name}</TableCell>
                    <TableCell>{v.email}</TableCell>
                    <TableCell className='capitalize'>{v.role}</TableCell>
                    <TableCell>
                      <Badge variant={v.disabled ? 'destructive' : 'outline'}>
                        {v.disabled ? 'Disabled' : 'Active'}
                      </Badge>
                    </TableCell>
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
