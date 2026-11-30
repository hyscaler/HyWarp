import { Button } from '@/components/ui/button'

/** Previous and next under a list that has more than one page. */
export function Pager({
  label,
  page,
  total,
  perPage,
  onPage,
}: {
  /** What the pages are of, for screen readers: "Members", "Activity". */
  label: string
  page: number
  total: number
  perPage: number
  onPage: (page: number) => void
}) {
  const pages = Math.max(1, Math.ceil(total / perPage))
  if (pages <= 1) return null
  return (
    <nav
      aria-label={`${label} pages`}
      className='flex items-center justify-end gap-2 text-sm'
    >
      <Button
        variant='outline'
        size='sm'
        disabled={page <= 1}
        onClick={() => onPage(page - 1)}
      >
        Previous
      </Button>
      <span aria-live='polite'>
        Page {page} of {pages}
      </span>
      <Button
        variant='outline'
        size='sm'
        disabled={page >= pages}
        onClick={() => onPage(page + 1)}
      >
        Next
      </Button>
    </nav>
  )
}
