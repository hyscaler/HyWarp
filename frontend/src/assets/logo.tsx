import { type SVGProps } from 'react'
import { cn } from '@/lib/utils'

/**
 * The HyWarp mark: an H whose crossbar bends from one stem to the other, the
 * short way between two points. The whole mark lives here, so a supplied
 * drawing replaces it in this one file; public/images/favicon*.svg carry the
 * same shapes with the colours written out.
 */
export function Logo({ className, ...props }: SVGProps<SVGSVGElement>) {
  return (
    <svg
      viewBox='0 0 32 32'
      xmlns='http://www.w3.org/2000/svg'
      height='24'
      width='24'
      fill='none'
      className={cn('size-6 shrink-0', className)}
      // Always shown next to the product name, so it adds nothing to read out.
      aria-hidden='true'
      {...props}
    >
      <rect width='32' height='32' rx='8' className='fill-primary' />
      <path
        d='M10.5 8.5v15M21.5 8.5v15M10.5 18.5c5.5 0 5.5-5 11-5'
        className='stroke-primary-foreground'
        strokeWidth='3'
        strokeLinecap='round'
        strokeLinejoin='round'
      />
    </svg>
  )
}
