import { useEffect, useState } from 'react'
import { Check, Copy } from 'lucide-react'
import { toast } from 'sonner'
import { cn } from '@/lib/utils'
import { Button } from '@/components/ui/button'

/**
 * A short link as the dashboard writes it everywhere: the host quiet, the
 * slug in bronze, the way the home page draws it. The scheme is left out;
 * `url` stays whole for copying.
 */
export function ShortLinkText({
  url,
  className,
}: {
  url: string
  className?: string
}) {
  const bare = url.replace(/^https?:\/\//, '')
  const cut = bare.lastIndexOf('/')
  const host = cut >= 0 ? bare.slice(0, cut + 1) : ''
  const slug = cut >= 0 ? bare.slice(cut + 1) : bare
  return (
    <span className={cn('min-w-0 font-medium wrap-anywhere', className)}>
      <span className='text-muted-foreground'>{host}</span>
      <span className='text-primary'>{slug}</span>
    </span>
  )
}

/** Copies `text`, says so in a toast, and shows a tick for a moment. */
export function CopyButton({
  text,
  label,
  className,
  variant = 'ghost',
  copiedText,
  children,
}: {
  text: string
  /** What is copied, for screen readers: "Copy https://s.example/go". */
  label: string
  className?: string
  variant?: 'ghost' | 'outline' | 'default'
  /** What the toast says once copied; the text itself by default. */
  copiedText?: string
  /** A visible label; an icon button without it. */
  children?: React.ReactNode
}) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), 1500)
    return () => clearTimeout(timer)
  }, [copied])
  const Icon = copied ? Check : Copy
  return (
    <Button
      type='button'
      variant={variant}
      size={children ? 'default' : 'icon'}
      className={cn(!children && 'size-8 pointer-coarse:size-11', className)}
      aria-label={children ? undefined : label}
      onClick={() =>
        navigator.clipboard.writeText(text).then(
          () => {
            setCopied(true)
            toast.success(copiedText ?? `Copied ${text}`)
          },
          () =>
            toast.error('Copying is not allowed here. Select the text instead.')
        )
      }
    >
      <Icon aria-hidden='true' />
      {children}
    </Button>
  )
}
