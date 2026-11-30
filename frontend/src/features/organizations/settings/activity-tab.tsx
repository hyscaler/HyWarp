import { getRouteApi } from '@tanstack/react-router'
import type { Workspace } from '@/api/types'
import { activityActor, describeActivity } from '@/lib/activity'
import { formatTimestamp } from '@/lib/format'
import { useActivity } from '@/hooks/use-organizations'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { Pager } from '../components/pager'

const route = getRouteApi('/_authenticated/organization/')
const PER_PAGE = 50

/** What happened in the organization, newest first, for admins and owners. */
export function ActivityTab({ organization }: { organization: Workspace }) {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const page = search.page ?? 1
  const activity = useActivity(organization.id, page, PER_PAGE, true)
  const items = activity.data?.items ?? []

  let note: string | null = null
  if (activity.isPending) note = 'Loading activity...'
  else if (activity.isError) note = 'The activity could not be loaded.'
  else if (items.length === 0) note = 'Nothing has happened here yet.'

  return (
    <section className='flex flex-col gap-3' aria-labelledby='activity-heading'>
      <div>
        <h2 id='activity-heading' className='text-lg font-semibold'>
          Activity
        </h2>
        <p className='text-sm text-muted-foreground'>
          Changes to members, invitations, links, tags and settings of{' '}
          {organization.name}, newest first. Only admins and owners see this.
        </p>
      </div>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>When</TableHead>
              <TableHead>Who</TableHead>
              <TableHead>What</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {note && (
              <TableRow>
                <TableCell
                  colSpan={3}
                  className='h-16 text-center text-muted-foreground'
                >
                  {note}
                </TableCell>
              </TableRow>
            )}
            {items.map((event) => (
              <TableRow key={event.id}>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(event.created_at)}
                </TableCell>
                <TableCell>{activityActor(event)}</TableCell>
                <TableCell className='min-w-48 wrap-anywhere'>
                  {describeActivity(event)}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
      {activity.data && (
        <Pager
          label='Activity'
          page={page}
          total={activity.data.total}
          perPage={activity.data.per_page}
          onPage={(next) =>
            navigate({ search: (prev) => ({ ...prev, page: next }) })
          }
        />
      )}
    </section>
  )
}
