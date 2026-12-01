import type { DayRange, LinkAnalytics } from '@/api/types'

/** Most days one analytics request may ask for. */
export const MAX_RANGE_DAYS = 366

/** The ranges offered as one click: a number of days ending today. */
export const RANGE_PRESETS = [7, 30, 90, 365] as const

/** Above this many days the chart shows a bar per week, not per day. */
export const DAILY_BARS_MAX = 92

const DAY_MS = 86_400_000

/** The UTC day of `now`, as `YYYY-MM-DD`. */
export function utcToday(now: Date = new Date()): string {
  return now.toISOString().slice(0, 10)
}

/** The milliseconds of a `YYYY-MM-DD` day at midnight UTC; `null` when it is not a date. */
function dayMillis(day: string): number | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(day)) return null
  const millis = Date.parse(`${day}T00:00:00Z`)
  // Date.parse rolls 2023-02-30 over into March: a day must read back as itself.
  if (Number.isNaN(millis)) return null
  return new Date(millis).toISOString().slice(0, 10) === day ? millis : null
}

/** Whether `day` is a calendar day written as `YYYY-MM-DD`. */
export function isDay(day: string): boolean {
  return dayMillis(day) !== null
}

/** The day `count` days after `day` (before, when negative); `day` itself when it is not a date. */
export function addDays(day: string, count: number): string {
  const millis = dayMillis(day)
  if (millis === null) return day
  return new Date(millis + count * DAY_MS).toISOString().slice(0, 10)
}

/** The last `days` days up to and including `today`. */
export function lastDays(days: number, today: string): DayRange {
  return { from: addDays(today, 1 - days), to: today }
}

/** How many days a range holds, both ends included; `null` when an end is not a date. */
export function rangeDays(range: DayRange): number | null {
  const from = dayMillis(range.from)
  const to = dayMillis(range.to)
  if (from === null || to === null) return null
  return Math.round((to - from) / DAY_MS) + 1
}

/** What is wrong with a range, in words for the person choosing it; `null` when it can be asked for. */
export function rangeProblem(range: DayRange): string | null {
  const days = rangeDays(range)
  if (days === null) return 'Choose both dates.'
  if (days < 1) return 'Choose a start on or before the end.'
  if (days > MAX_RANGE_DAYS) return `Choose at most ${MAX_RANGE_DAYS} days.`
  return null
}

/** The preset a range is, when it ends today: the number of days, else `null`. */
export function presetOf(range: DayRange, today: string): number | null {
  if (range.to !== today) return null
  const days = rangeDays(range)
  return RANGE_PRESETS.find((preset) => preset === days) ?? null
}

/** One bar of the clicks chart: a day, or a week of days. */
export interface ChartBar {
  /** The day, or `first to last` for a week. */
  label: string
  clicks: number
  bots: number
}

/**
 * The bars of the clicks chart: one per day up to `DAILY_BARS_MAX` days, and
 * above that one per seven days counted from the first, so a year fits a
 * phone.
 */
export function chartBars(series: LinkAnalytics['series']): ChartBar[] {
  if (series.length <= DAILY_BARS_MAX) {
    return series.map((day) => ({
      label: day.day,
      clicks: day.clicks,
      bots: day.bots,
    }))
  }
  const bars: ChartBar[] = []
  for (let start = 0; start < series.length; start += 7) {
    const week = series.slice(start, start + 7)
    const first = week[0].day
    const last = week[week.length - 1].day
    bars.push({
      label: first === last ? first : `${first} to ${last}`,
      clicks: week.reduce((sum, day) => sum + day.clicks, 0),
      bots: week.reduce((sum, day) => sum + day.bots, 0),
    })
  }
  return bars
}

/** `part` of `whole` in whole percent; 0 when there is no whole. */
export function percent(part: number, whole: number): number {
  return whole > 0 ? Math.round((part / whole) * 100) : 0
}

/** How a count compares with the one of the period before it. */
export type PeriodChange =
  { kind: 'same' } | { kind: 'new' } | { kind: 'up' | 'down'; percent: number }

/**
 * `current` against `previous`: up or down by a whole percent, the same, or
 * new when the period before had nothing to compare with.
 */
export function periodChange(current: number, previous: number): PeriodChange {
  if (current === previous) return { kind: 'same' }
  if (previous === 0) return { kind: 'new' }
  const percent = Math.round((Math.abs(current - previous) / previous) * 100)
  return { kind: current > previous ? 'up' : 'down', percent }
}

/** A country's name from its ISO 3166-1 code, in the reader's language; the code when it has none. */
export function countryName(code: string, locale?: string): string {
  try {
    const names = new Intl.DisplayNames(locale ? [locale] : undefined, {
      type: 'region',
    })
    // Without a name of its own a region reads as its code.
    return names.of(code) as string
  } catch {
    return code
  }
}

const DEVICE_NAMES: Record<string, string> = {
  phone: 'Phone',
  tablet: 'Tablet',
  desktop: 'Desktop',
  other: 'Other',
}

/** A device kind as the page writes it. */
export function deviceName(device: string): string {
  return DEVICE_NAMES[device] ?? device
}

/** What a click was made with: the device, system and browser that are known, or `Unknown`. */
export function agentName(click: {
  device: string
  system: string
  browser: string
}): string {
  const known = [
    click.device === 'other' ? '' : deviceName(click.device),
    click.system === 'Other' ? '' : click.system,
    click.browser === 'Other' ? '' : click.browser,
  ].filter(Boolean)
  return known.length > 0 ? known.join(', ') : 'Unknown'
}

/** Where a click came from: the city and country, either alone, or nothing. */
export function placeName(
  click: { city: string; country: string },
  locale?: string
): string {
  const country = click.country ? countryName(click.country, locale) : ''
  return [click.city, country].filter(Boolean).join(', ')
}
