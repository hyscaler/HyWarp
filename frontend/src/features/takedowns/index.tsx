import { useState } from 'react'
import { Ban, MoreHorizontal } from 'lucide-react'
import { toast } from 'sonner'
import type { Takedown } from '@/api/abuse'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { matchesQuery } from '@/lib/search'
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
import { ConfirmDialog } from '@/components/confirm-dialog'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { PageHeader } from '@/components/layout/page-header'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListMessage,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { ListToolbar, SearchField } from '@/components/list/list-toolbar'
import { RelativeTime } from '@/components/relative-time'
import { TakeDownDialog } from './components/take-down-dialog'

type DialogState =
  | { kind: 'take-down' }
  | { kind: 'lift'; takedown: Takedown }
  | { kind: 'history'; takedown: Takedown }
  | null

const COLUMNS = 5

/**
 * Links taken down by site admins (ADR 0016). Each shows only its slug,
 * target and workspace name; the destination is plain text, never a link.
 */
export function Takedowns() {
  const { data, isPending, isError } = useTakedowns()
  const [dialog, setDialog] = useState<DialogState>(null)
  const [query, setQuery] = useState('')
  const close = () => setDialog(null)
  const all = data?.items ?? []
  const items = all.filter((t) =>
    matchesQuery(query, t.slug, t.target_url, t.workspace_name, t.reason)
  )

  let body: React.ReactNode
  if (isPending) {
    body = <ListMessage columns={COLUMNS}>Loading takedowns...</ListMessage>
  } else if (isError) {
    body = (
      <ListMessage columns={COLUMNS}>
        The takedowns could not be loaded. Reload the page to try again.
      </ListMessage>
    )
  } else if (all.length === 0) {
    body = <ListMessage columns={COLUMNS}>No link is taken down.</ListMessage>
  } else if (items.length === 0) {
    body = (
      <ListMessage columns={COLUMNS}>
        No takedown&apos;s slug, destination, workspace or reason contains
        &ldquo;{query.trim()}&rdquo;.
      </ListMessage>
    )
  } else {
    body = items.map((takedown) => (
      <ListRow key={takedown.id}>
        <TakedownCells
          takedown={takedown}
          at={takedown.created_at}
          when='Taken down'
        />
        <ListCell kind='actions'>
          <DropdownMenu modal={false}>
            <DropdownMenuTrigger asChild>
              <Button
                variant='ghost'
                size='icon'
                className='size-8 pointer-coarse:size-11'
              >
                <MoreHorizontal aria-hidden='true' />
                <span className='sr-only'>Actions for /{takedown.slug}</span>
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align='end'>
              <DropdownMenuItem
                onClick={() => setDialog({ kind: 'history', takedown })}
              >
                History
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem
                onClick={() => setDialog({ kind: 'lift', takedown })}
              >
                Lift the takedown
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </ListCell>
      </ListRow>
    ))
  }

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-5 sm:gap-6'>
        <PageHeader
          title='Takedowns'
          description='Links disabled for abuse. They answer 410 Gone on every host, and their workspace cannot change them.'
        />
        <ListToolbar
          search={
            <SearchField
              value={query}
              onChange={setQuery}
              label='Search takedowns'
              placeholder='Search slugs, destinations and reasons'
            />
          }
          primary={
            <Button
              variant='destructive'
              onClick={() => setDialog({ kind: 'take-down' })}
            >
              <Ban aria-hidden='true' /> Take down a link
            </Button>
          }
        />
        <TakedownTable when='Taken down' caption='Takedowns in force'>
          {body}
        </TakedownTable>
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

function TakedownTable({
  when,
  caption,
  children,
}: {
  when: string
  caption: string
  children: React.ReactNode
}) {
  return (
    <ListTable caption={caption}>
      <ListHeader>
        <ListHead>Slug and destination</ListHead>
        <ListHead>Workspace</ListHead>
        <ListHead>Reason</ListHead>
        <ListHead>{when}</ListHead>
        <ListHead>
          <span className='sr-only'>Actions</span>
        </ListHead>
      </ListHeader>
      <ListBody>{children}</ListBody>
    </ListTable>
  )
}

function TakedownCells({
  takedown,
  at,
  when,
}: {
  takedown: Takedown
  at: number
  when: string
}) {
  return (
    <>
      <ListCell kind='primary' className='md:max-w-96'>
        <div className='font-mono font-medium'>/{takedown.slug}</div>
        <div
          className='truncate font-mono text-xs text-muted-foreground'
          title={takedown.target_url}
        >
          {takedown.target_url}
        </div>
      </ListCell>
      <ListCell label='Workspace'>{takedown.workspace_name}</ListCell>
      <ListCell
        label='Reason'
        className='wrap-anywhere whitespace-normal md:min-w-48'
      >
        {takedown.reason}
      </ListCell>
      <ListCell label={when}>
        <RelativeTime seconds={at} />
      </ListCell>
    </>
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
    <section className='flex flex-col gap-3 pt-4' aria-labelledby='lifted'>
      <h2 id='lifted' className='text-base font-semibold'>
        Lifted
      </h2>
      <TakedownTable when='Lifted' caption='Lifted takedowns'>
        {data.items.map((takedown) => (
          <ListRow key={takedown.id}>
            <TakedownCells
              takedown={takedown}
              at={takedown.lifted_at ?? takedown.updated_at}
              when='Lifted'
            />
            <ListCell kind='actions'>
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
                <span className='sr-only'> /{takedown.slug}</span>
              </Button>
            </ListCell>
          </ListRow>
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
