import { getRouteApi } from '@tanstack/react-router'
import { activityActor } from '@/lib/activity'
import { formatTimestamp } from '@/lib/format'
import { useAudit } from '@/hooks/use-audit'
import { Button } from '@/components/ui/button'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'

const route = getRouteApi('/_authenticated/audit/')
const PER_PAGE = 50

/** Who did what, newest first. */
export function Audit() {
  const { page = 1 } = route.useSearch()
  const navigate = route.useNavigate()
  const { data, isPending, isError } = useAudit(page, PER_PAGE)
  const pages = data ? Math.max(1, Math.ceil(data.total / data.per_page)) : 1

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        <div>
          <h1 className='text-2xl font-bold tracking-tight'>Audit log</h1>
          <p className='text-muted-foreground'>
            Sign-ins and changes to accounts, newest first.
          </p>
        </div>
        <div className='overflow-x-auto rounded-md border'>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>When</TableHead>
                <TableHead>Who</TableHead>
                <TableHead>Action</TableHead>
                <TableHead>Target</TableHead>
                <TableHead>Address</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {isPending && (
                <TableRow>
                  <TableCell colSpan={5}>Loading events...</TableCell>
                </TableRow>
              )}
              {isError && (
                <TableRow>
                  <TableCell colSpan={5}>
                    The events could not be loaded.
                  </TableCell>
                </TableRow>
              )}
              {data?.items.map((event) => (
                <TableRow key={event.id}>
                  <TableCell className='text-nowrap'>
                    {formatTimestamp(event.created_at)}
                  </TableCell>
                  <TableCell>{activityActor(event, 'System')}</TableCell>
                  <TableCell className='font-mono text-xs'>
                    {event.action}
                  </TableCell>
                  <TableCell>{event.target}</TableCell>
                  <TableCell className='font-mono text-xs'>
                    {event.ip}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
        {data && pages > 1 && (
          <div className='flex items-center justify-end gap-2 text-sm'>
            <Button
              variant='outline'
              size='sm'
              disabled={page <= 1}
              onClick={() => navigate({ search: { page: page - 1 } })}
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
              onClick={() => navigate({ search: { page: page + 1 } })}
            >
              Next
            </Button>
          </div>
        )}
      </Main>
    </>
  )
}
