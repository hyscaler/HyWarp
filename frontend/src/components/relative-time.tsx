import { formatTimestamp, relativeTime } from '@/lib/format'
import { cn } from '@/lib/utils'
import { useNow } from '@/hooks/use-now'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

/**
 * A time as people say it ("3 hours ago"), with the exact date and time on
 * hover and on keyboard focus. `null` reads as `empty`.
 */
export function RelativeTime({
  seconds,
  empty = 'Never',
  className,
}: {
  seconds: number | null | undefined
  empty?: string
  className?: string
}) {
  const now = useNow()
  if (seconds === null || seconds === undefined) {
    return (
      <span className={cn('text-muted-foreground', className)}>{empty}</span>
    )
  }
  const exact = formatTimestamp(seconds)
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <time
          dateTime={new Date(seconds * 1000).toISOString()}
          tabIndex={0}
          className={cn(
            'rounded-sm whitespace-nowrap underline decoration-muted-foreground/60 decoration-dotted underline-offset-4 outline-none focus-visible:ring-2 focus-visible:ring-ring',
            className
          )}
        >
          {relativeTime(seconds, now)}
        </time>
      </TooltipTrigger>
      <TooltipContent>{exact}</TooltipContent>
    </Tooltip>
  )
}
