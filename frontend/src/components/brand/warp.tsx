import { type SVGProps } from 'react'
import { cn } from '@/lib/utils'

/**
 * The bend from the mark's crossbar, on its own: one line that leaves level,
 * turns and arrives level again. Decoration only.
 */
export function WarpCurve({ className, ...props }: SVGProps<SVGSVGElement>) {
  return (
    <svg
      viewBox='0 0 64 40'
      fill='none'
      stroke='currentColor'
      strokeWidth='3'
      strokeLinecap='round'
      className={cn('pointer-events-none', className)}
      aria-hidden='true'
      {...props}
    >
      <path d='M3 34c28 0 30-28 58-28' />
    </svg>
  )
}

/** Where each lane of the field starts, top to bottom. */
const LANES = [-120, -40, 40, 120, 200, 280, 360, 440]

/**
 * The background of a brand panel: a soft bronze light in one corner and
 * lanes that bend the way the mark does. It fills its nearest positioned
 * parent and sits behind that parent's content.
 */
export function WarpField({ className }: { className?: string }) {
  return (
    <div
      className={cn(
        'pointer-events-none absolute inset-0 -z-10 overflow-hidden',
        className
      )}
      aria-hidden='true'
    >
      <div className='absolute inset-0 bg-[radial-gradient(70%_55%_at_18%_12%,color-mix(in_oklab,var(--primary)_22%,transparent),transparent)]' />
      <div className='absolute inset-0 bg-[radial-gradient(60%_50%_at_100%_100%,color-mix(in_oklab,var(--primary)_12%,transparent),transparent)]' />
      <svg
        viewBox='0 0 800 800'
        preserveAspectRatio='xMidYMid slice'
        fill='none'
        className='absolute inset-0 size-full stroke-primary/15'
        strokeWidth='1.5'
      >
        {LANES.map((y) => (
          <path
            key={y}
            d={`M-60 ${y + 420}C320 ${y + 420} 480 ${y} 860 ${y}`}
          />
        ))}
      </svg>
    </div>
  )
}
