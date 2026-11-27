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
