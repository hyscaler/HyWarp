import { Outlet, useLocation } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { Check } from 'lucide-react'
import { Logo } from '@/assets/logo'
import { SETUP_STEPS, useSetupStore } from '@/stores/setup-store'
import { cn } from '@/lib/utils'
import { ThemeSwitch } from '@/components/theme-switch'
import { STEP_TITLES } from './steps'

export function SetupLayout() {
  const pathname = useLocation({ select: (location) => location.pathname })
  const completed = useSetupStore((state) => state.completed)
  const current = Number(pathname.split('step-')[1] ?? 1)

  return (
    <div className='min-h-svh bg-muted/40'>
      <header className='flex items-center justify-between border-b bg-background px-4 py-3'>
        <div className='flex items-center gap-2'>
          <Logo />
          <span className='font-medium'>{APP_NAME} installation</span>
        </div>
        <ThemeSwitch />
      </header>
      <main className='mx-auto flex w-full max-w-2xl flex-col gap-6 px-4 py-8'>
        <ol className='flex flex-wrap items-center gap-x-4 gap-y-2 text-sm'>
          {SETUP_STEPS.map((step) => {
            const done = completed.includes(step)
            return (
              <li
                key={step}
                aria-current={step === current ? 'step' : undefined}
                className={cn(
                  'flex items-center gap-2',
                  step === current ? 'font-medium' : 'text-muted-foreground'
                )}
              >
                <span
                  className={cn(
                    'flex size-6 items-center justify-center rounded-full border text-xs',
                    step === current && 'border-primary',
                    done && 'border-primary bg-primary text-primary-foreground'
                  )}
                >
                  {done ? <Check className='size-3' /> : step}
                </span>
                {STEP_TITLES[step]}
              </li>
            )
          })}
        </ol>
        <Outlet />
      </main>
    </div>
  )
}
