import { getRouteApi } from '@tanstack/react-router'
import { activityActor } from '@/lib/activity'
import { useAudit } from '@/hooks/use-audit'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { PageHeader } from '@/components/layout/page-header'
import { ListPager } from '@/components/list/list-pager'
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

const route = getRouteApi('/_authenticated/audit/')
const PER_PAGE = 50
const COLUMNS = 5

/** Who did what, newest first. */
export function Audit() {
  const { page = 1 } = route.useSearch()
  const navigate = route.useNavigate()
  const { data, isPending, isError } = useAudit(page, PER_PAGE)

  let body: React.ReactNode
  if (isPending)
    body = <ListMessage columns={COLUMNS}>Loading events...</ListMessage>
  else if (isError || !data) {
    body = (
      <ListMessage columns={COLUMNS}>
        The events could not be loaded. Reload the page to try again.
      </ListMessage>
    )
  } else if (data.items.length === 0) {
    body = <ListMessage columns={COLUMNS}>No events on this page.</ListMessage>
  } else {
    body = data.items.map((event) => (
      <ListRow key={event.id}>
        <ListCell kind='primary'>
          <code className='rounded bg-muted px-1.5 py-0.5 font-mono text-xs'>
            {event.action}
          </code>
        </ListCell>
        <ListCell label='Who' className='wrap-anywhere'>
          {activityActor(event)}
        </ListCell>
        <ListCell
          label='Target'
          className='wrap-anywhere text-muted-foreground'
        >
          {event.target || 'None'}
        </ListCell>
        <ListCell label='Address' className='font-mono text-xs'>
          {event.ip || 'Unknown'}
        </ListCell>
        <ListCell kind='actions' className='text-sm'>
          <RelativeTime seconds={event.created_at} />
        </ListCell>
      </ListRow>
    ))
  }

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-5 sm:gap-6'>
        <PageHeader
          title='Audit log'
          description='Sign-ins and changes to accounts, links and organizations on this server, newest first.'
        />
        <ListTable caption='Audit events'>
          <ListHeader>
            <ListHead>Action</ListHead>
            <ListHead>Who</ListHead>
            <ListHead>Target</ListHead>
            <ListHead>Address</ListHead>
            <ListHead className='text-end'>When</ListHead>
          </ListHeader>
          <ListBody>{body}</ListBody>
        </ListTable>
        {data && (
          <ListPager
            label='Audit log'
            noun={['event', 'events']}
            page={page}
            total={data.total}
            perPage={data.per_page}
            onPage={(next) => navigate({ search: { page: next } })}
          />
        )}
      </Main>
    </>
  )
}
