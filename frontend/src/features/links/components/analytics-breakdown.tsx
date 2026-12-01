import { percent } from '@/lib/analytics'

type Item = { key: string; label: string; clicks: number }

type Props = {
  title: string
  /** The ten values with the most clicks, most first. */
  items: Item[]
  /** What to say when there are none. */
  empty?: string
}

/**
 * The clicks of a range by one property: each value with its count and its
 * share of the values listed, as a number and as a bar.
 */
export function AnalyticsBreakdown({
  title,
  items,
  empty = 'No click by a person in this range.',
}: Props) {
  const whole = items.reduce((sum, item) => sum + item.clicks, 0)
  return (
    <section className='rounded-lg border bg-card p-4'>
      <h2 className='font-semibold'>{title}</h2>
      {items.length === 0 ? (
        <p className='mt-2 text-sm text-muted-foreground'>{empty}</p>
      ) : (
        <ul className='mt-2 text-sm'>
          {items.map((item) => {
            const share = percent(item.clicks, whole)
            return (
              <li
                key={item.key}
                className='grid grid-cols-[minmax(0,1fr)_auto] gap-x-3 gap-y-1 py-1.5'
              >
                <span className='truncate' title={item.label}>
                  {item.label}
                </span>
                <span className='tabular-nums'>
                  {item.clicks.toLocaleString()}{' '}
                  <span className='text-muted-foreground'>{share}%</span>
                </span>
                <span
                  aria-hidden='true'
                  className='col-span-2 h-1.5 rounded-full bg-muted'
                >
                  <span
                    className='block h-full rounded-full bg-primary'
                    style={{ width: `${share}%` }}
                  />
                </span>
              </li>
            )
          })}
        </ul>
      )}
    </section>
  )
}
