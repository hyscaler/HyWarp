import * as React from 'react'
import { MoreHorizontal, Search, X } from 'lucide-react'
import { cn } from '@/lib/utils'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'

/**
 * The one row above a list: a search that runs as you type, compact
 * filters, the page's one primary action and a menu for the rest. On a
 * phone the search takes the first line and the rest wrap under it.
 */
export function ListToolbar({
  search,
  filters,
  primary,
  more,
  className,
}: {
  search?: React.ReactNode
  filters?: React.ReactNode
  primary?: React.ReactNode
  /** Items of the "More actions" menu; no menu without them. */
  more?: React.ReactNode
  className?: string
}) {
  return (
    <div className={cn('flex flex-wrap items-center gap-2', className)}>
      {search && (
        <div className='w-full min-w-0 sm:w-auto sm:max-w-sm sm:flex-1'>
          {search}
        </div>
      )}
      {filters}
      <div className='ms-auto flex items-center gap-2'>
        {more && <MoreMenu>{more}</MoreMenu>}
        {primary}
      </div>
    </div>
  )
}

export function MoreMenu({
  children,
  label = 'More actions',
}: {
  children: React.ReactNode
  label?: string
}) {
  return (
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <Button variant='outline' size='icon' aria-label={label}>
          <MoreHorizontal aria-hidden='true' />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align='end' className='min-w-44'>
        {children}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/**
 * A search box with the magnifier inside it and a way to clear it. The
 * page debounces the value (`useDebouncedValue`), so there is no Search
 * button to press.
 */
export function SearchField({
  value,
  onChange,
  label,
  placeholder,
}: {
  value: string
  onChange: (value: string) => void
  /** What is searched, for screen readers: "Search links". */
  label: string
  placeholder: string
}) {
  const input = React.useRef<HTMLInputElement>(null)
  return (
    <div role='search' className='relative'>
      <Search
        aria-hidden='true'
        className='pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground'
      />
      <input
        ref={input}
        type='search'
        aria-label={label}
        placeholder={placeholder}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === 'Escape' && value) {
            event.preventDefault()
            onChange('')
          }
        }}
        className={cn(
          'flex h-9 w-full min-w-0 rounded-md border border-input bg-transparent ps-9 pe-9 text-base shadow-xs outline-none placeholder:text-muted-foreground md:text-sm dark:bg-input-fill/30',
          'focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/50 pointer-coarse:h-11',
          '[&::-webkit-search-cancel-button]:appearance-none'
        )}
      />
      {value && (
        <button
          type='button'
          aria-label='Clear the search'
          onClick={() => {
            onChange('')
            input.current?.focus()
          }}
          className='absolute end-1 top-1/2 inline-flex size-7 -translate-y-1/2 items-center justify-center rounded-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring pointer-coarse:size-10'
        >
          <X className='size-4' aria-hidden='true' />
        </button>
      )}
    </div>
  )
}
