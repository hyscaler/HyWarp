import { useState } from 'react'
import type { DayRange } from '@/api/types'
import {
  RANGE_PRESETS,
  lastDays,
  presetOf,
  rangeProblem,
} from '@/lib/analytics'
import { cn } from '@/lib/utils'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'

type Props = {
  range: DayRange
  /** The UTC day it is now, the last day a range can usefully end on. */
  today: string
  onChange: (range: DayRange) => void
}

/**
 * Chooses the days the page shows: a preset ending today, or two dates. A
 * range that cannot be asked for stays in the fields with what is wrong
 * under them, and the page keeps showing the last good one.
 */
export function AnalyticsRange({ range, today, onChange }: Props) {
  const [draft, setDraft] = useState(range)
  const problem = rangeProblem(draft)
  const preset = presetOf(range, today)

  const change = (next: DayRange) => {
    setDraft(next)
    if (rangeProblem(next) === null) onChange(next)
  }

  return (
    <div className='flex flex-col gap-3'>
      <div className='flex flex-wrap items-end gap-x-4 gap-y-3'>
        <div
          role='group'
          aria-label='Range ending today'
          className='inline-flex flex-wrap rounded-lg border bg-card p-0.5'
        >
          {RANGE_PRESETS.map((days) => (
            <button
              key={days}
              type='button'
              aria-pressed={days === preset}
              onClick={() => change(lastDays(days, today))}
              className={cn(
                'min-h-8 rounded-md px-3 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring pointer-coarse:min-h-11',
                days === preset
                  ? 'bg-primary font-medium text-primary-foreground'
                  : 'text-muted-foreground hover:text-foreground'
              )}
            >
              {days} days
            </button>
          ))}
        </div>
        <div className='flex flex-wrap items-end gap-3'>
          <div className='grid gap-1.5'>
            <Label htmlFor='analytics-from'>From</Label>
            <Input
              id='analytics-from'
              type='date'
              className='w-40'
              value={draft.from}
              max={draft.to}
              aria-invalid={problem !== null}
              aria-describedby='analytics-range-note'
              onChange={(event) =>
                change({ ...draft, from: event.target.value })
              }
            />
          </div>
          <div className='grid gap-1.5'>
            <Label htmlFor='analytics-to'>To</Label>
            <Input
              id='analytics-to'
              type='date'
              className='w-40'
              value={draft.to}
              min={draft.from}
              aria-invalid={problem !== null}
              aria-describedby='analytics-range-note'
              onChange={(event) => change({ ...draft, to: event.target.value })}
            />
          </div>
        </div>
      </div>
      <p
        id='analytics-range-note'
        role={problem ? 'alert' : undefined}
        className='text-sm text-muted-foreground'
      >
        {problem ?? 'Days are counted in UTC.'}
      </p>
    </div>
  )
}
