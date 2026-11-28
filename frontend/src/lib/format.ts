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
