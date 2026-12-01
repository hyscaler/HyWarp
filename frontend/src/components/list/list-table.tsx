import * as React from 'react'
import { cn } from '@/lib/utils'

/*
 * The table every list page uses. On a wide screen it is a quiet table: one
 * frame, a muted header and hairlines between rows. Below the md breakpoint
 * each row becomes a stacked card: the primary cell on top with the row's
 * menu beside it, then each other cell under its label. The explicit roles
 * keep the table's meaning for screen readers when the layout changes, so
 * a phone never scrolls a list sideways.
 */

export function ListTable({
  className,
  caption,
  children,
}: {
  className?: string
  /** What the table lists, for screen readers. */
  caption: string
  children: React.ReactNode
}) {
  return (
    <div
      className={cn(
        'overflow-hidden rounded-xl border bg-card text-card-foreground',
        className
      )}
    >
      <table role='table' className='w-full text-sm max-md:block'>
        <caption className='sr-only'>{caption}</caption>
        {children}
      </table>
    </div>
  )
}

export function ListHeader({ children }: { children: React.ReactNode }) {
  return (
    <thead role='rowgroup' className='bg-muted/50 max-md:sr-only'>
      <tr role='row' className='border-b'>
        {children}
      </tr>
    </thead>
  )
}

export function ListHead({
  className,
  children,
  ...props
}: React.ComponentProps<'th'>) {
  return (
    <th
      role='columnheader'
      scope='col'
      className={cn(
        'h-10 px-4 text-start align-middle text-xs font-medium whitespace-nowrap text-muted-foreground',
        className
      )}
      {...props}
    >
      {children}
    </th>
  )
}

export function ListBody({ children }: { children: React.ReactNode }) {
  return (
    <tbody role='rowgroup' className='max-md:block'>
      {children}
    </tbody>
  )
}

export function ListRow({ className, ...props }: React.ComponentProps<'tr'>) {
  return (
    <tr
      role='row'
      className={cn(
        'border-b transition-colors last:border-0 hover:bg-muted/40',
        'max-md:grid max-md:grid-cols-[minmax(0,1fr)_auto] max-md:items-start max-md:gap-x-3 max-md:gap-y-1.5 max-md:px-4 max-md:py-3',
        className
      )}
      {...props}
    />
  )
}

type CellKind = 'primary' | 'field' | 'actions'

const CELL: Record<CellKind, string> = {
  // Top left of the card, without a label: the cell that names the row.
  primary: 'max-md:col-start-1 max-md:row-start-1',
  // Under the primary cell, after its label.
  field:
    'max-md:col-span-2 max-md:flex max-md:items-baseline max-md:gap-3 max-md:before:w-24 max-md:before:shrink-0 max-md:before:text-xs max-md:before:text-muted-foreground max-md:before:content-[attr(data-label)]',
  // Top right of the card, beside the primary cell.
  actions:
    'text-end max-md:col-start-2 max-md:row-start-1 max-md:-me-2 max-md:-mt-1',
}

export function ListCell({
  kind = 'field',
  label,
  className,
  ...props
}: React.ComponentProps<'td'> & {
  kind?: CellKind
  /** The column's name, shown before the value on a phone. */
  label?: string
}) {
  return (
    <td
      role='cell'
      data-label={label}
      className={cn(
        'px-4 py-3 align-middle max-md:block max-md:min-w-0 max-md:p-0',
        CELL[kind],
        className
      )}
      {...props}
    />
  )
}

/** A row that says the list is loading, empty or failed, across every column. */
export function ListMessage({
  columns,
  children,
}: {
  columns: number
  children: React.ReactNode
}) {
  return (
    <tr role='row' className='max-md:block'>
      <td
        role='cell'
        colSpan={columns}
        className='px-4 py-10 text-center text-sm text-muted-foreground max-md:block'
      >
        {children}
      </td>
    </tr>
  )
}
