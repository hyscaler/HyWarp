import type { DayRange } from '@/api/types'
import { deviceName, placeName } from '@/lib/analytics'
import { useLinkClicks } from '@/hooks/use-links'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { RelativeTime } from '@/components/relative-time'

type Props = {
  id: number
  range: DayRange
  /** Whether the installation keeps places, so the column is worth showing. */
  location: boolean
}

/** A value the visitor's browser did not tell, or that is not known. */
function Unknown({ text = 'Unknown' }: { text?: string }) {
  return <span className='text-muted-foreground'>{text}</span>
}

/** A name the server reads from the user agent; `Other` when it found none. */
function named(value: string) {
  return value && value !== 'Other' ? value : <Unknown />
}

/**
 * The single clicks of a range, newest first, fifty at a time: when, on
 * what, from where. On a phone each click is a stacked row.
 */
export function AnalyticsClicks({ id, range, location }: Props) {
  const clicks = useLinkClicks(id, range, true)
  const items = clicks.data?.pages.flatMap((page) => page.items) ?? []

  if (clicks.isPending) {
    return <p className='text-sm text-muted-foreground'>Loading clicks...</p>
  }
  if (clicks.isError) {
    return (
      <p role='alert' className='text-sm'>
        The clicks could not be loaded. Reload the page to try again.
      </p>
    )
  }
  if (items.length === 0) {
    return (
      <p className='rounded-xl border bg-card p-6 text-sm text-muted-foreground'>
        No single click is kept for this range. Clicks made before detailed
        analytics were turned on, or longer ago than they are kept, show only in
        the counts above.
      </p>
    )
  }

  return (
    <div className='grid gap-3'>
      <ListTable caption='Recent clicks, newest first'>
        <ListHeader>
          <ListHead>Time</ListHead>
          <ListHead>Device</ListHead>
          <ListHead>System</ListHead>
          <ListHead>Browser</ListHead>
          <ListHead>Referrer</ListHead>
          {location && <ListHead>Location</ListHead>}
          <ListHead>Screen</ListHead>
        </ListHeader>
        <ListBody>
          {items.map((click) => (
            <ListRow key={click.id}>
              <ListCell kind='primary' className='whitespace-nowrap'>
                <RelativeTime seconds={click.at} />
                {click.bot && (
                  <Badge
                    variant='outline'
                    className='ms-2'
                    title='A crawler, link preview or script'
                  >
                    Bot
                  </Badge>
                )}
              </ListCell>
              <ListCell label='Device'>
                {click.device === 'other' ? (
                  <Unknown />
                ) : (
                  deviceName(click.device)
                )}
              </ListCell>
              <ListCell label='System'>{named(click.system)}</ListCell>
              <ListCell label='Browser'>{named(click.browser)}</ListCell>
              <ListCell label='Referrer' className='md:max-w-56 md:truncate'>
                {click.referrer_host || <Unknown text='None' />}
              </ListCell>
              {location && (
                <ListCell label='Location'>
                  {placeName(click) || <Unknown />}
                </ListCell>
              )}
              <ListCell
                label='Screen'
                className='whitespace-nowrap tabular-nums'
              >
                {click.screen_width && click.screen_height ? (
                  `${click.screen_width} × ${click.screen_height}`
                ) : (
                  <Unknown text='Not reported' />
                )}
              </ListCell>
            </ListRow>
          ))}
        </ListBody>
      </ListTable>
      {clicks.hasNextPage && (
        <div>
          <Button
            variant='outline'
            disabled={clicks.isFetchingNextPage}
            onClick={() => clicks.fetchNextPage()}
          >
            {clicks.isFetchingNextPage ? 'Loading...' : 'Show older clicks'}
          </Button>
        </div>
      )}
    </div>
  )
}
