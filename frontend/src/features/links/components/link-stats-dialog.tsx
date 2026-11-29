import { useState } from 'react'
import type { LinkStats, ShortLink } from '@/api/types'
import { useLinkStats } from '@/hooks/use-links'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'

const RANGES = [7, 30, 90, 365] as const

/**
 * Clicks per UTC day: the part by programs (crawlers, previews) is grey, on
 * top. Both parts keep 3:1 against the page, and a 1px gap parts them.
 */
function Chart({ series }: { series: LinkStats['series'] }) {
  const most = Math.max(1, ...series.map((day) => day.clicks))
  return (
    <div
      role='img'
      aria-label={`Clicks per day, ${series.length} days`}
      className='flex h-40 items-end gap-px'
    >
      {series.map((day) => (
        <div
          key={day.day}
          title={`${day.day}: ${day.clicks} ${day.clicks === 1 ? 'click' : 'clicks'}${day.bots ? `, ${day.bots} by bots` : ''}`}
          className='flex h-full min-w-px flex-1 flex-col justify-end gap-px'
        >
          <div
            className='bg-muted-foreground'
            style={{ height: `${(day.bots / most) * 100}%` }}
          />
          <div
            className='bg-primary'
            style={{ height: `${((day.clicks - day.bots) / most) * 100}%` }}
          />
        </div>
      ))}
    </div>
  )
}

/** A link's clicks over the last days, and where they came from. */
export function LinkStatsDialog({
  link,
  onClose,
}: {
  link: ShortLink
  onClose: () => void
}) {
  const [days, setDays] = useState<number>(30)
  const { data, isPending, isError } = useLinkStats(link.id, days)
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-2xl'>
        <DialogHeader>
          <DialogTitle>Statistics of {link.slug}</DialogTitle>
          <DialogDescription>
            Clicks per UTC day. No visitor is identified; only the referring
            host is kept.
          </DialogDescription>
        </DialogHeader>
        <div className='flex flex-wrap gap-2'>
          {RANGES.map((range) => (
            <Button
              key={range}
              size='sm'
              variant={range === days ? 'default' : 'outline'}
              aria-pressed={range === days}
              onClick={() => setDays(range)}
            >
              {range} days
            </Button>
          ))}
        </div>
        {isPending && <p className='text-sm'>Loading statistics...</p>}
        {isError && (
          <p className='text-sm'>The statistics could not be loaded.</p>
        )}
        {data && (
          <div className='flex flex-col gap-4'>
            <p className='text-sm'>
              <strong>{data.total.toLocaleString()}</strong> clicks in all,{' '}
              <strong>{data.range_clicks.toLocaleString()}</strong> from{' '}
              {data.from} to {data.to}
              {data.range_bots > 0 &&
                ` (${data.range_bots.toLocaleString()} by bots)`}
              .
            </p>
            <Chart series={data.series} />
            <div>
              <h3 className='mb-1 text-sm font-medium'>Top referrers</h3>
              {data.referrers.length === 0 ? (
                <p className='text-sm text-muted-foreground'>
                  No referrer in this range.
                </p>
              ) : (
                <ul className='text-sm'>
                  {data.referrers.map((referrer) => (
                    <li
                      key={referrer.host}
                      className='flex justify-between gap-4 border-b py-1 last:border-0'
                    >
                      <span className='truncate font-mono'>
                        {referrer.host}
                      </span>
                      <span className='tabular-nums'>
                        {referrer.clicks.toLocaleString()}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </div>
        )}
      </DialogContent>
    </Dialog>
  )
}
