import type { DayRange } from '@/api/types'
import { deviceName, placeName } from '@/lib/analytics'
import { formatTimestamp } from '@/lib/format'
import { useLinkClicks } from '@/hooks/use-links'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'

type Props = {
  id: number
  range: DayRange
  /** Whether the installation keeps places, so the column is worth showing. */
  location: boolean
}

/**
 * The single clicks of a range, newest first, fifty at a time. The table
 * scrolls sideways on a narrow screen; its frame takes the focus so the
 * keyboard can scroll it too.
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
      <p className='rounded-lg border bg-card p-6 text-sm text-muted-foreground'>
        No single click is kept for this range. Clicks made before detailed
        analytics were turned on, or longer ago than they are kept, show only in
        the counts above.
      </p>
    )
  }

  return (
    <div className='grid gap-3'>
      <div
        role='region'
        aria-label='Recent clicks'
        tabIndex={0}
        className='overflow-x-auto rounded-lg border bg-card focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none'
      >
        <table className='w-full caption-bottom text-sm'>
          <TableHeader>
            <TableRow>
              <TableHead scope='col'>Time</TableHead>
              <TableHead scope='col'>Address</TableHead>
              <TableHead scope='col'>Device</TableHead>
              <TableHead scope='col'>Referrer</TableHead>
              {location && <TableHead scope='col'>Location</TableHead>}
              <TableHead scope='col'>Screen</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {items.map((click) => (
              <TableRow key={click.id}>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(click.at)}
                </TableCell>
                <TableCell className='font-mono text-nowrap'>
                  {click.ip || 'Unknown'}
                </TableCell>
                <TableCell className='text-nowrap'>
                  <span title={click.user_agent}>
                    {deviceName(click.device)}, {click.system}, {click.browser}
                  </span>{' '}
                  {click.bot && <Badge variant='secondary'>Bot</Badge>}
                </TableCell>
                <TableCell className='max-w-56 truncate'>
                  {click.referrer_host || 'None'}
                </TableCell>
                {location && (
                  <TableCell className='text-nowrap'>
                    {placeName(click) || 'Unknown'}
                  </TableCell>
                )}
                <TableCell className='text-nowrap tabular-nums'>
                  {click.screen_width && click.screen_height
                    ? `${click.screen_width} × ${click.screen_height}`
                    : 'Not reported'}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </table>
      </div>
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
