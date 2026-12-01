import { ListPager } from '@/components/list/list-pager'

/** The list pager of the organization page's tabs. */
export function Pager({
  label,
  noun = ['in all', 'in all'],
  page,
  total,
  perPage,
  onPage,
}: {
  /** What the pages are of, for screen readers: "Members", "Activity". */
  label: string
  /** One row and many rows: ['member', 'members']. */
  noun?: [string, string]
  page: number
  total: number
  perPage: number
  onPage: (page: number) => void
}) {
  return (
    <ListPager
      label={label}
      noun={noun}
      page={page}
      total={total}
      perPage={perPage}
      onPage={onPage}
    />
  )
}
