import { ChevronLeft, ChevronRight } from 'lucide-react'
import { Button } from '@/components/ui/button'

/**
 * Under a list: which rows show out of how many, and previous and next
 * when there is more than one page. Quiet on purpose: most lists fit on
 * one page.
 */
export function ListPager({
  label,
  noun,
  page,
  total,
  perPage,
  onPage,
}: {
  /** What the pages are of, for screen readers: "Links". */
  label: string
  /** One row and many rows: ['link', 'links']. */
  noun: [string, string]
  page: number
  total: number
  perPage: number
  onPage: (page: number) => void
}) {
  if (total === 0) return null
  const pages = Math.max(1, Math.ceil(total / perPage))
  const first = (page - 1) * perPage + 1
  const last = Math.min(total, page * perPage)
  const count = `${total.toLocaleString()} ${total === 1 ? noun[0] : noun[1]}`
  return (
    <nav
      aria-label={`${label} pages`}
      className='flex flex-wrap items-center justify-between gap-2 text-sm text-muted-foreground'
    >
      <span aria-live='polite'>
        {pages > 1
          ? `${first.toLocaleString()} to ${last.toLocaleString()} of ${count}`
          : count}
      </span>
      {pages > 1 && (
        <div className='flex items-center gap-1'>
          <Button
            variant='ghost'
            size='sm'
            disabled={page <= 1}
            onClick={() => onPage(page - 1)}
          >
            <ChevronLeft aria-hidden='true' /> Previous
          </Button>
          <Button
            variant='ghost'
            size='sm'
            disabled={page >= pages}
            onClick={() => onPage(page + 1)}
          >
            Next <ChevronRight aria-hidden='true' />
          </Button>
        </div>
      )}
    </nav>
  )
}
