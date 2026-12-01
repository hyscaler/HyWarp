/** The preview page of a short link: its short URL with a `+` added. */
export function previewUrl(shortUrl: string): string {
  return `${shortUrl}+`
}

/** Unix seconds as the value of a `datetime-local` input, in local time. */
export function toLocalInput(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return ''
  const date = new Date(seconds * 1000)
  const pad = (n: number) => String(n).padStart(2, '0')
  return (
    `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}` +
    `T${pad(date.getHours())}:${pad(date.getMinutes())}`
  )
}

/** The Unix seconds of a `datetime-local` value; `null` when empty or invalid. */
export function fromLocalInput(value: string): number | null {
  if (!value) return null
  const millis = new Date(value).getTime()
  return Number.isNaN(millis) ? null : Math.floor(millis / 1000)
}

/** The steps a relative time is told in, each with its length in seconds. */
const RELATIVE_UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ['year', 365 * 86_400],
  ['month', 30 * 86_400],
  ['week', 7 * 86_400],
  ['day', 86_400],
  ['hour', 3_600],
  ['minute', 60],
]

/**
 * How long ago (or how soon) `seconds` is from `now`, both Unix seconds, in
 * the largest whole unit: "3 hours ago", "in 2 days", "yesterday". Under a
 * minute reads as "now"; `null` reads as "Never".
 */
export function relativeTime(
  seconds: number | null | undefined,
  now: number,
  locale?: string
): string {
  if (seconds === null || seconds === undefined) return 'Never'
  const format = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' })
  const diff = seconds - now
  for (const [unit, length] of RELATIVE_UNITS) {
    if (Math.abs(diff) >= length) {
      return format.format(Math.trunc(diff / length), unit)
    }
  }
  return format.format(0, 'second')
}

/** Formats Unix seconds for display; `null` reads as "Never". */
export function formatTimestamp(
  seconds: number | null | undefined,
  locale?: string
): string {
  if (seconds === null || seconds === undefined) return 'Never'
  return new Date(seconds * 1000).toLocaleString(locale, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}
