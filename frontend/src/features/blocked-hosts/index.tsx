import { useState } from 'react'
import { ShieldBan } from 'lucide-react'
import { toast } from 'sonner'
import type { BlockedHost } from '@/api/abuse'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import {
  useBlockedHostHistory,
  useBlockedHosts,
  useDeletedBlockedHosts,
  useRestoreBlockedHost,
  useUnblockHost,
} from '@/hooks/use-abuse'
import { Button } from '@/components/ui/button'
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
import { ConfirmDialog } from '@/components/confirm-dialog'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { BlockHostDialog } from './components/block-host-dialog'

type DialogState =
  | { kind: 'block' }
  | { kind: 'remove'; host: BlockedHost }
  | { kind: 'history'; host: BlockedHost }
  | null

/** Hosts no link may point at, for site admins (ADR 0016). */
export function BlockedHosts() {
  const { data, isPending, isError } = useBlockedHosts()
  const [dialog, setDialog] = useState<DialogState>(null)
  const close = () => setDialog(null)

  let body: React.ReactNode
  if (isPending) {
    body = <MessageRow>Loading blocked hosts...</MessageRow>
  } else if (isError) {
    body = <MessageRow>The blocked hosts could not be loaded.</MessageRow>
  } else if (data.items.length === 0) {
    body = <MessageRow>No host is blocked.</MessageRow>
  } else {
    body = data.items.map((host) => (
      <TableRow key={host.id}>
        <TableCell className='font-mono font-medium'>{host.pattern}</TableCell>
        <TableCell className='min-w-48 wrap-anywhere whitespace-normal'>
          {host.reason}
        </TableCell>
        <TableCell className='text-nowrap'>
          {formatTimestamp(host.created_at)}
        </TableCell>
        <TableCell className='sticky-end text-end text-nowrap'>
          <Button
            variant='ghost'
            size='sm'
            onClick={() => setDialog({ kind: 'history', host })}
          >
            History
          </Button>
          <Button
            variant='outline'
            size='sm'
            onClick={() => setDialog({ kind: 'remove', host })}
          >
            Remove
          </Button>
        </TableCell>
      </TableRow>
    ))
  }

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        <div className='flex flex-wrap items-end justify-between gap-2'>
          <div>
            <h1 className='text-2xl font-bold tracking-tight'>Blocked hosts</h1>
            <p className='text-muted-foreground'>
              A blocked host and its subdomains cannot be a link&apos;s
              destination. Links to them answer 410 Gone.
            </p>
          </div>
          <Button onClick={() => setDialog({ kind: 'block' })}>
            <ShieldBan /> Block host
          </Button>
        </div>
        <div className='overflow-x-auto rounded-md border'>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Host</TableHead>
                <TableHead>Reason</TableHead>
                <TableHead>Blocked</TableHead>
                <TableHead className='sticky-end'>
                  <span className='sr-only'>Actions</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>{body}</TableBody>
          </Table>
        </div>
        <RemovedHosts />
      </Main>

      <BlockHostDialog open={dialog?.kind === 'block'} onClose={close} />
      {dialog?.kind === 'remove' && (
        <RemoveDialog host={dialog.host} onClose={close} />
      )}
      {dialog?.kind === 'history' && (
        <HistoryDialog host={dialog.host} onClose={close} />
      )}
    </>
  )
}

function MessageRow({ children }: { children: React.ReactNode }) {
  return (
    <TableRow>
      <TableCell colSpan={4} className='h-24 text-center'>
        {children}
      </TableCell>
    </TableRow>
  )
}

function RemoveDialog({
  host,
  onClose,
}: {
  host: BlockedHost
  onClose: () => void
}) {
  const unblock = useUnblockHost()
  return (
    <ConfirmDialog
      open
      onOpenChange={(next) => !next && onClose()}
      title='Remove blocked host'
      desc={`Allow ${host.pattern} again? Links to it redirect again at once. You can block it again later.`}
      confirmText='Remove'
      destructive
      isLoading={unblock.isPending}
      handleConfirm={() =>
        unblock.mutate(host.id, {
          onSuccess: () => {
            toast.success(`${host.pattern} is allowed again.`)
            onClose()
          },
          onError: handleServerError,
        })
      }
    />
  )
}

/** Removed hosts, most recently removed first, each with a way back. */
function RemovedHosts() {
  const { data } = useDeletedBlockedHosts()
  const restore = useRestoreBlockedHost()
  if (!data || data.items.length === 0) return null
  return (
    <section className='flex flex-col gap-2'>
      <h2 className='text-lg font-semibold'>Removed</h2>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Host</TableHead>
              <TableHead>Reason</TableHead>
              <TableHead>Removed</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {data.items.map((host) => (
              <TableRow key={host.id}>
                <TableCell className='font-mono'>{host.pattern}</TableCell>
                <TableCell className='min-w-48 wrap-anywhere whitespace-normal'>
                  {host.reason}
                </TableCell>
                <TableCell className='text-nowrap'>
                  {host.deleted_at !== null && formatTimestamp(host.deleted_at)}
                </TableCell>
                <TableCell className='sticky-end text-end'>
                  <Button
                    variant='outline'
                    size='sm'
                    disabled={restore.isPending}
                    onClick={() =>
                      restore.mutate(host.id, {
                        onSuccess: () =>
                          toast.success(`${host.pattern} is blocked again.`),
                        onError: handleServerError,
                      })
                    }
                  >
                    Block again
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    </section>
  )
}

function HistoryDialog({
  host,
  onClose,
}: {
  host: BlockedHost
  onClose: () => void
}) {
  const { data, isPending, isError } = useBlockedHostHistory(host.id)
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-2xl'>
        <DialogHeader>
          <DialogTitle>History of {host.pattern}</DialogTitle>
          <DialogDescription>Every change, oldest first.</DialogDescription>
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
                  <TableHead>Reason</TableHead>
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
                    <TableCell>{v.reason}</TableCell>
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
