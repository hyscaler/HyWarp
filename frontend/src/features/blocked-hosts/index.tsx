import { useState } from 'react'
import { MoreHorizontal, ShieldBan } from 'lucide-react'
import { toast } from 'sonner'
import type { BlockedHost } from '@/api/abuse'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { matchesQuery } from '@/lib/search'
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
import { BlockHostDialog } from './components/block-host-dialog'

type DialogState =
  | { kind: 'block' }
  | { kind: 'remove'; host: BlockedHost }
  | { kind: 'history'; host: BlockedHost }
  | null

const COLUMNS = 4

/** Hosts no link may point at, for site admins (ADR 0016). */
export function BlockedHosts() {
  const { data, isPending, isError } = useBlockedHosts()
  const [dialog, setDialog] = useState<DialogState>(null)
  const [query, setQuery] = useState('')
  const close = () => setDialog(null)
  const all = data?.items ?? []
  const items = all.filter((host) =>
    matchesQuery(query, host.pattern, host.reason)
  )

  let body: React.ReactNode
  if (isPending) {
    body = <ListMessage columns={COLUMNS}>Loading blocked hosts...</ListMessage>
  } else if (isError) {
    body = (
      <ListMessage columns={COLUMNS}>
        The blocked hosts could not be loaded. Reload the page to try again.
      </ListMessage>
    )
  } else if (all.length === 0) {
    body = (
      <ListMessage columns={COLUMNS}>
        No host is blocked. Block one to stop links from pointing at it.
      </ListMessage>
    )
  } else if (items.length === 0) {
    body = (
      <ListMessage columns={COLUMNS}>
        No blocked host or reason contains &ldquo;{query.trim()}&rdquo;.
      </ListMessage>
    )
  } else {
    body = items.map((host) => (
      <ListRow key={host.id}>
        <ListCell
          kind='primary'
          className='font-mono font-medium wrap-anywhere'
        >
          {host.pattern}
        </ListCell>
        <ListCell
          label='Reason'
          className='wrap-anywhere whitespace-normal md:min-w-48'
        >
          {host.reason || (
            <span className='text-muted-foreground'>None given</span>
          )}
        </ListCell>
        <ListCell label='Blocked'>
          <RelativeTime seconds={host.created_at} />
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
                <span className='sr-only'>Actions for {host.pattern}</span>
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align='end'>
              <DropdownMenuItem
                onClick={() => setDialog({ kind: 'history', host })}
              >
                History
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem
                variant='destructive'
                onClick={() => setDialog({ kind: 'remove', host })}
              >
                Remove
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
          title='Blocked hosts'
          description="A blocked host and its subdomains cannot be a link's destination. Links to them answer 410 Gone."
        />
        <ListToolbar
          search={
            <SearchField
              value={query}
              onChange={setQuery}
              label='Search blocked hosts'
              placeholder='Search hosts and reasons'
            />
          }
          primary={
            <Button onClick={() => setDialog({ kind: 'block' })}>
              <ShieldBan aria-hidden='true' /> Block host
            </Button>
          }
        />
        <ListTable caption='Blocked hosts'>
          <ListHeader>
            <ListHead>Host</ListHead>
            <ListHead>Reason</ListHead>
            <ListHead>Blocked</ListHead>
            <ListHead>
              <span className='sr-only'>Actions</span>
            </ListHead>
          </ListHeader>
          <ListBody>{body}</ListBody>
        </ListTable>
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
    <section
      className='flex flex-col gap-3 pt-4'
      aria-labelledby='removed-hosts'
    >
      <h2 id='removed-hosts' className='text-base font-semibold'>
        Removed
      </h2>
      <ListTable caption='Removed blocked hosts'>
        <ListHeader>
          <ListHead>Host</ListHead>
          <ListHead>Reason</ListHead>
          <ListHead>Removed</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>
          {data.items.map((host) => (
            <ListRow key={host.id}>
              <ListCell kind='primary' className='font-mono wrap-anywhere'>
                {host.pattern}
              </ListCell>
              <ListCell
                label='Reason'
                className='wrap-anywhere whitespace-normal md:min-w-48'
              >
                {host.reason || (
                  <span className='text-muted-foreground'>None given</span>
                )}
              </ListCell>
              <ListCell label='Removed'>
                <RelativeTime seconds={host.deleted_at} />
              </ListCell>
              <ListCell kind='actions'>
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
                  Block again<span className='sr-only'> {host.pattern}</span>
                </Button>
              </ListCell>
            </ListRow>
          ))}
        </ListBody>
      </ListTable>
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
