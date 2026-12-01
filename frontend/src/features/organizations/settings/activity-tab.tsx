import { getRouteApi } from '@tanstack/react-router'
import type { Workspace } from '@/api/types'
import { activityActor, describeActivity } from '@/lib/activity'
import { useActivity } from '@/hooks/use-organizations'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListMessage,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { RelativeTime } from '@/components/relative-time'
import { Pager } from '../components/pager'

const route = getRouteApi('/_authenticated/organization/')
const PER_PAGE = 50
const COLUMNS = 2

/** What happened in the organization, newest first, for admins and owners. */
export function ActivityTab({ organization }: { organization: Workspace }) {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const page = search.page ?? 1
  const activity = useActivity(organization.id, page, PER_PAGE, true)
  const items = activity.data?.items ?? []

  let note: string | null = null
  if (activity.isPending) note = 'Loading activity...'
  else if (activity.isError) {
    note = 'The activity could not be loaded. Reload the page to try again.'
  } else if (items.length === 0) note = 'Nothing has happened here yet.'

  return (
    <section className='flex flex-col gap-4' aria-labelledby='activity-heading'>
      <div>
        <h2 id='activity-heading' className='text-base font-semibold'>
          Activity
        </h2>
        <p className='text-sm text-muted-foreground'>
          Changes to members, invitations, links, tags and settings of{' '}
          {organization.name}, newest first. Only admins and owners see this.
        </p>
      </div>
      <ListTable caption={`Activity in ${organization.name}`}>
        <ListHeader>
          <ListHead>What happened</ListHead>
          <ListHead className='text-end'>When</ListHead>
        </ListHeader>
        <ListBody>
          {note && <ListMessage columns={COLUMNS}>{note}</ListMessage>}
          {items.map((event) => (
            <ListRow key={event.id}>
              <ListCell kind='primary' className='wrap-anywhere'>
                <span className='font-medium'>{activityActor(event)}</span>{' '}
                <span className='text-muted-foreground'>
                  {describeActivity(event)}
                </span>
              </ListCell>
              <ListCell kind='actions' className='text-sm'>
                <RelativeTime seconds={event.created_at} />
              </ListCell>
            </ListRow>
          ))}
        </ListBody>
      </ListTable>
      {activity.data && (
        <Pager
          label='Activity'
          noun={['event', 'events']}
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
