import { useState } from 'react'
import { Ban } from 'lucide-react'
import { toast } from 'sonner'
import type { Takedown } from '@/api/abuse'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import {
  useLiftTakedown,
  useLiftedTakedowns,
  useRestoreTakedown,
  useTakedownHistory,
  useTakedowns,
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
import { TakeDownDialog } from './components/take-down-dialog'

type DialogState =
  | { kind: 'take-down' }
  | { kind: 'lift'; takedown: Takedown }
  | { kind: 'history'; takedown: Takedown }
  | null

/**
 * Links taken down by site admins (ADR 0016). Each shows only its slug,
 * target and workspace name; the destination is plain text, never a link.
 */
export function Takedowns() {
  const { data, isPending, isError } = useTakedowns()
  const [dialog, setDialog] = useState<DialogState>(null)
  const close = () => setDialog(null)

  let body: React.ReactNode
  if (isPending) {
    body = <MessageRow>Loading takedowns...</MessageRow>
  } else if (isError) {
    body = <MessageRow>The takedowns could not be loaded.</MessageRow>
  } else if (data.items.length === 0) {
    body = <MessageRow>No link is taken down.</MessageRow>
  } else {
    body = data.items.map((takedown) => (
      <TableRow key={takedown.id}>
        <TakedownCells takedown={takedown} at={takedown.created_at} />
        <TableCell className='sticky-end text-end text-nowrap'>
          <Button
            variant='ghost'
            size='sm'
            onClick={() => setDialog({ kind: 'history', takedown })}
          >
            History
          </Button>
          <Button
            variant='outline'
            size='sm'
            onClick={() => setDialog({ kind: 'lift', takedown })}
          >
            Lift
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
            <h1 className='text-2xl font-bold tracking-tight'>Takedowns</h1>
            <p className='text-muted-foreground'>
              Links disabled for abuse. They answer 410 Gone on every host.
            </p>
          </div>
          <Button
            variant='destructive'
            onClick={() => setDialog({ kind: 'take-down' })}
          >
            <Ban /> Take down
          </Button>
        </div>
        <TakedownTable when='Taken down'>{body}</TakedownTable>
        <LiftedTakedowns />
      </Main>

      <TakeDownDialog open={dialog?.kind === 'take-down'} onClose={close} />
      {dialog?.kind === 'lift' && (
        <LiftDialog takedown={dialog.takedown} onClose={close} />
      )}
      {dialog?.kind === 'history' && (
        <HistoryDialog takedown={dialog.takedown} onClose={close} />
      )}
    </>
  )
}

const COLUMNS = 6

function TakedownTable({
  when,
  children,
}: {
  when: string
  children: React.ReactNode
}) {
  return (
    <div className='overflow-x-auto rounded-md border'>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Slug</TableHead>
            <TableHead>Destination</TableHead>
            <TableHead>Workspace</TableHead>
            <TableHead>Reason</TableHead>
            <TableHead>{when}</TableHead>
            <TableHead className='sticky-end'>
              <span className='sr-only'>Actions</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>{children}</TableBody>
      </Table>
    </div>
  )
}

function TakedownCells({ takedown, at }: { takedown: Takedown; at: number }) {
  return (
    <>
      <TableCell className='font-mono font-medium'>{takedown.slug}</TableCell>
      <TableCell className='font-mono text-xs' title={takedown.target_url}>
        <div className='max-w-80 truncate'>{takedown.target_url}</div>
      </TableCell>
      <TableCell>{takedown.workspace_name}</TableCell>
      <TableCell className='min-w-48 wrap-anywhere whitespace-normal'>
        {takedown.reason}
      </TableCell>
      <TableCell className='text-nowrap'>{formatTimestamp(at)}</TableCell>
    </>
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

function LiftDialog({
  takedown,
  onClose,
}: {
  takedown: Takedown
  onClose: () => void
}) {
  const lift = useLiftTakedown()
  return (
    <ConfirmDialog
      open
      onOpenChange={(next) => !next && onClose()}
      title='Lift takedown'
      desc={`Let /${takedown.slug} redirect again? Its owners can change it again too.`}
      confirmText='Lift'
      isLoading={lift.isPending}
      handleConfirm={() =>
        lift.mutate(takedown.id, {
          onSuccess: () => {
            toast.success(`/${takedown.slug} redirects again.`)
            onClose()
          },
          onError: handleServerError,
        })
      }
    />
  )
}

/** Lifted takedowns, most recently lifted first, each with a way back. */
function LiftedTakedowns() {
  const { data } = useLiftedTakedowns()
  const restore = useRestoreTakedown()
  if (!data || data.items.length === 0) return null
  return (
    <section className='flex flex-col gap-2'>
      <h2 className='text-lg font-semibold'>Lifted</h2>
      <TakedownTable when='Lifted'>
        {data.items.map((takedown) => (
          <TableRow key={takedown.id}>
            <TakedownCells
              takedown={takedown}
              at={takedown.lifted_at ?? takedown.updated_at}
            />
            <TableCell className='sticky-end text-end'>
              <Button
                variant='outline'
                size='sm'
                disabled={restore.isPending}
                onClick={() =>
                  restore.mutate(takedown.id, {
                    onSuccess: () =>
                      toast.success(`/${takedown.slug} is taken down again.`),
                    onError: handleServerError,
                  })
                }
              >
                Take down again
              </Button>
            </TableCell>
          </TableRow>
        ))}
      </TakedownTable>
    </section>
  )
}

function HistoryDialog({
  takedown,
  onClose,
}: {
  takedown: Takedown
  onClose: () => void
}) {
  const { data, isPending, isError } = useTakedownHistory(takedown.id)
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-2xl'>
        <DialogHeader>
          <DialogTitle>History of the takedown of /{takedown.slug}</DialogTitle>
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
