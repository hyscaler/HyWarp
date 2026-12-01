import { Link } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { Logo } from '@/assets/logo'
import { cn } from '@/lib/utils'
import { useSiteHosts } from '@/hooks/use-site'
import { ProductShowcase } from '@/components/brand/product-showcase'
import { WarpCurve, WarpField } from '@/components/brand/warp'
import { ThemeSwitch } from '@/components/theme-switch'

type AuthLayoutProps = {
  children: React.ReactNode
}

const CAN_DO = [
  'Custom endings',
  'Click statistics',
  'QR codes',
  'Tags',
  'Expiry dates',
  'Organizations',
  'API tokens',
  'CSV import and export',
]

// The pages put their form in a card. Beside the brand panel the form stands
// on the page itself, so the card loses its frame here and its title grows.
const BARE_CARD =
  '[&_[data-slot=card]]:max-w-none [&_[data-slot=card]]:border-0 [&_[data-slot=card]]:bg-transparent [&_[data-slot=card]]:py-0 [&_[data-slot=card]]:shadow-none [&_[data-slot=card-content]]:px-0 [&_[data-slot=card-footer]]:px-0 [&_[data-slot=card-header]]:px-0 [&_[data-slot=card-title]]:text-2xl'

/**
 * The frame of every signed-out page: the brand panel beside the form on a
 * wide screen, and a short brand bar above the form on a narrow one.
 */
export function AuthLayout({ children }: AuthLayoutProps) {
  const { shortHost } = useSiteHosts()
  return (
    // At least the screen's height, so a form taller than a phone scrolls
    // instead of losing its top edge. A very wide screen shows the page a
    // quarter larger, and the height allows for that.
    <div className='grid min-h-svh grid-rows-[auto_1fr] min-[2200px]:min-h-[80svh] min-[2200px]:[zoom:1.25] lg:grid-cols-2 lg:grid-rows-1'>
      {/* Dark stone in both themes: `dark` gives the panel the dark palette */}
      <header className='dark relative isolate flex flex-col bg-background text-foreground lg:border-e'>
        <WarpField />
        <h1 className='flex h-16 items-center px-4 sm:px-8 lg:h-auto lg:px-12 lg:pt-10 2xl:px-16 2xl:pt-14'>
          <Link
            to='/'
            className='flex items-center gap-2.5 text-lg font-semibold'
          >
            <Logo className='size-8' />
            {APP_NAME}
          </Link>
        </h1>
        <div className='hidden flex-1 flex-col px-12 pb-10 lg:flex 2xl:px-16 2xl:pb-14'>
          {/* The picture goes first when the screen is short */}
          <div className='flex flex-1 items-center py-8 [@media(max-height:52rem)]:hidden'>
            <ProductShowcase
              host={shortHost}
              className='mx-auto w-full max-w-sm 2xl:max-w-xl'
            />
          </div>
          <p className='mt-auto w-fit rounded-md border px-2.5 py-1 text-sm text-muted-foreground'>
            Open source under AGPL-3.0
          </p>
          <p className='mt-5 max-w-2xl text-4xl leading-[1.08] font-semibold tracking-tight text-balance 2xl:text-5xl'>
            Every link you shorten stays on this server.
          </p>
          <p className='mt-4 max-w-xl text-pretty text-muted-foreground 2xl:text-lg'>
            Make short links with your own endings, see how often each one is
            clicked, and print them as QR codes.
          </p>
          <ul className='mt-6 flex max-w-xl flex-wrap gap-2 text-sm'>
            {CAN_DO.map((item) => (
              <li key={item} className='rounded-md bg-secondary px-2.5 py-1'>
                {item}
              </li>
            ))}
          </ul>
          <p className='mt-8 text-sm text-muted-foreground'>
            Your links and their statistics are kept in this server's own
            database.
          </p>
        </div>
      </header>
      <main className='relative isolate flex flex-col items-center overflow-hidden px-4 pt-16 pb-10 sm:px-8 lg:justify-center lg:py-16'>
        <div
          className='pointer-events-none absolute inset-0 -z-10 hidden text-primary md:block'
          aria-hidden='true'
        >
          <div className='absolute inset-0 bg-[radial-gradient(45%_40%_at_100%_0%,color-mix(in_oklab,var(--primary)_14%,transparent),transparent),radial-gradient(45%_40%_at_0%_100%,color-mix(in_oklab,var(--primary)_10%,transparent),transparent)]' />
          <WarpCurve className='absolute start-[8%] top-[16%] w-16 opacity-50' />
          <WarpCurve className='absolute end-[9%] bottom-[14%] w-24 -scale-x-100 opacity-40' />
          <span className='absolute end-[14%] top-[24%] size-4 rounded-full border-[3px] border-current opacity-40' />
          <span className='absolute start-[13%] bottom-[22%] size-2.5 rounded-full bg-current opacity-50' />
        </div>
        <div className='absolute end-3 top-3 sm:end-6 sm:top-6'>
          <ThemeSwitch />
        </div>
        <div
          className={cn(
            'flex w-full max-w-sm flex-col 2xl:max-w-md',
            BARE_CARD
          )}
        >
          {children}
        </div>
      </main>
    </div>
  )
}
