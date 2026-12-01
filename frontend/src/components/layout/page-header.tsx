import { cn } from '@/lib/utils'

/** A page's title and what it is for, the same on every signed-in page. */
export function PageHeader({
  title,
  description,
  className,
  children,
}: {
  title: React.ReactNode
  description?: React.ReactNode
  className?: string
  /** Anything that sits beside the title on a wide screen. */
  children?: React.ReactNode
}) {
  return (
    <div
      className={cn(
        'flex flex-wrap items-end justify-between gap-x-6 gap-y-3',
        className
      )}
    >
      <div className='min-w-0'>
        <h1 className='text-2xl font-semibold tracking-tight text-balance sm:text-3xl'>
          {title}
        </h1>
        {description && (
          <p className='mt-1 max-w-2xl text-pretty text-muted-foreground'>
            {description}
          </p>
        )}
      </div>
      {children}
    </div>
  )
}
