/**
 * Whether any of `fields` contains `query`, without regard to case or the
 * spaces around it. An empty query matches everything. For lists the
 * server sends whole, which are filtered in the browser.
 */
export function matchesQuery(
  query: string,
  ...fields: (string | null | undefined)[]
): boolean {
  const wanted = query.trim().toLocaleLowerCase()
  if (!wanted) return true
  return fields.some((field) =>
    (field ?? '').toLocaleLowerCase().includes(wanted)
  )
}
