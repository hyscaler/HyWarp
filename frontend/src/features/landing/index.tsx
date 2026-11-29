import { Link } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { ArrowRight, Gauge, LockKeyhole, Server } from 'lucide-react'
import { Logo } from '@/assets/logo'
import { SIGN_IN_PATH } from '@/lib/paths'
import { Button } from '@/components/ui/button'
import { ThemeSwitch } from '@/components/theme-switch'

const FEATURES = [
  {
    icon: Server,
    title: 'One binary',
    text: 'Download it, start it and finish setup in the browser. It needs nothing but a database.',
  },
  {
    icon: LockKeyhole,
    title: 'Secure by default',
    text: 'Passwords are hashed, two-factor sign-in is available and sign-in attempts are rate limited.',
  },
  {
    icon: Gauge,
    title: 'Teams and scripts',
    text: 'Share links in an organization with roles, or create them from scripts with API tokens.',
  },
]

export function Landing() {
  return (
    <div className='flex min-h-svh flex-col'>
      <header className='border-b'>
        <div className='mx-auto flex h-16 max-w-5xl items-center gap-2 px-4'>
          <Logo />
          <span className='font-medium'>{APP_NAME}</span>
          <div className='ms-auto flex items-center gap-2'>
            <ThemeSwitch />
            <Button variant='ghost' asChild>
              <Link to={SIGN_IN_PATH}>Sign in</Link>
            </Button>
            <Button asChild>
              <Link to='/sign-up'>Get started</Link>
            </Button>
          </div>
        </div>
      </header>
      <main className='flex-1'>
        <section className='mx-auto max-w-3xl px-4 py-20 text-center sm:py-28'>
          <h1 className='text-4xl font-semibold tracking-tight text-balance sm:text-5xl'>
            {APP_NAME}
          </h1>
          <p className='mt-4 text-lg text-pretty text-muted-foreground'>
            Short links you host yourself, with click statistics, for you and
            your team.
          </p>
          <div className='mt-8 flex flex-wrap justify-center gap-3'>
            <Button size='lg' asChild>
              <Link to={SIGN_IN_PATH}>
                Sign in <ArrowRight />
              </Link>
            </Button>
          </div>
        </section>
        <section className='mx-auto grid max-w-5xl gap-6 px-4 pb-20 sm:grid-cols-3'>
          {FEATURES.map((feature) => (
            <div key={feature.title} className='rounded-lg border p-6'>
              <feature.icon className='size-5 text-muted-foreground' />
              <h2 className='mt-4 font-medium'>{feature.title}</h2>
              <p className='mt-2 text-sm text-muted-foreground'>
                {feature.text}
              </p>
            </div>
          ))}
        </section>
      </main>
      <footer className='border-t'>
        <div className='mx-auto max-w-5xl px-4 py-6 text-sm text-muted-foreground'>
          {APP_NAME}
        </div>
      </footer>
    </div>
  )
}
