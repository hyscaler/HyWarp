import type { LinkAnalytics } from '@/api/types'
import { DAILY_BARS_MAX, chartBars } from '@/lib/analytics'
import { cn } from '@/lib/utils'

/**
 * Clicks per UTC day, or per week for a long range: the part by people in the
 * primary color, the part by programs (crawlers, previews) grey on top. Both
 * keep 3:1 against the card in either theme, and a 1px gap parts them. The
 * same numbers follow as a table for screen readers.
 */
export function AnalyticsChart({
  series,
  empty = 'Share the short link, or choose a longer range.',
  className,
}: {
  series: LinkAnalytics['series']
  /** What to do about a range without clicks. */
  empty?: string
  className?: string
}) {
  const bars = chartBars(series)
  const most = Math.max(1, ...bars.map((bar) => bar.clicks))
  const weekly = series.length > DAILY_BARS_MAX
  const total = bars.reduce((sum, bar) => sum + bar.clicks, 0)
  const first = series[0]?.day
  const last = series[series.length - 1]?.day

  if (total === 0) {
    return (
      <p
        className={cn(
          'rounded-lg border bg-card p-6 text-sm text-muted-foreground',
          className
        )}
      >
        No clicks from {first} to {last}. {empty}
      </p>
    )
  }

  return (
    <figure className={cn('rounded-lg border bg-card p-4', className)}>
      <figcaption className='mb-3 flex flex-wrap items-center justify-between gap-x-4 gap-y-1 text-sm'>
        <span>
          {weekly ? 'Clicks per week' : 'Clicks per day'}, at most{' '}
          <span className='tabular-nums'>{most.toLocaleString()}</span>
        </span>
        <span className='flex gap-4 text-muted-foreground'>
          <span className='flex items-center gap-1.5'>
            <span
              aria-hidden='true'
              className='size-2.5 rounded-sm bg-primary'
            />
            People
          </span>
          <span className='flex items-center gap-1.5'>
            <span
              aria-hidden='true'
              className='size-2.5 rounded-sm bg-muted-foreground'
            />
            Bots
          </span>
        </span>
      </figcaption>
      <div aria-hidden='true' className='flex h-48 items-end gap-px border-b'>
        {bars.map((bar) => (
          <div
            key={bar.label}
            title={`${bar.label}: ${bar.clicks.toLocaleString()} ${bar.clicks === 1 ? 'click' : 'clicks'}${bar.bots ? `, ${bar.bots.toLocaleString()} by bots` : ''}`}
            className='flex h-full min-w-0 flex-1 flex-col justify-end gap-px hover:bg-muted'
          >
            <div
              className='bg-muted-foreground'
              style={{ height: `${(bar.bots / most) * 100}%` }}
            />
            <div
              className='bg-primary'
              style={{ height: `${((bar.clicks - bar.bots) / most) * 100}%` }}
            />
          </div>
        ))}
      </div>
      <div
        aria-hidden='true'
        className='mt-1 flex justify-between text-xs text-muted-foreground tabular-nums'
      >
        <span>{first}</span>
        <span>{last}</span>
      </div>
      <table className='sr-only'>
        <caption>
          {weekly ? 'Clicks per week' : 'Clicks per day'}, {first} to {last}
        </caption>
        <thead>
          <tr>
            <th scope='col'>{weekly ? 'Week' : 'Day'}</th>
            <th scope='col'>Clicks</th>
            <th scope='col'>Of them by bots</th>
          </tr>
        </thead>
        <tbody>
          {bars.map((bar) => (
            <tr key={bar.label}>
              <th scope='row'>{bar.label}</th>
              <td>{bar.clicks}</td>
              <td>{bar.bots}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </figure>
  )
}
