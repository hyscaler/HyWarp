import { Link } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { Check, ExternalLink, Minus } from 'lucide-react'
import { Logo } from '@/assets/logo'
import { SIGN_IN_PATH } from '@/lib/paths'
import { cn } from '@/lib/utils'
import { usePrivacyUrl, useSiteHosts } from '@/hooks/use-site'
import { Button } from '@/components/ui/button'
import { ProductShowcase } from '@/components/brand/product-showcase'
import { WarpField } from '@/components/brand/warp'
import { ThemeSwitch } from '@/components/theme-switch'

const SOURCE_URL = 'https://github.com/hyscaler/HyWarp'
const WEBSITE_URL = 'https://hywarp.com'

// One width for every section: wide enough to use a large screen, with
// gutters that grow with it.
const SHELL = 'mx-auto w-full max-w-[112rem] px-4 sm:px-8 lg:px-12 2xl:px-20'
const SECTION = 'scroll-mt-4 py-16 sm:py-20 lg:py-28'
const HEADING =
  'text-3xl font-semibold tracking-tight text-balance sm:text-4xl 2xl:text-5xl'
const LEAD = 'mt-4 max-w-xl text-lg text-pretty text-muted-foreground'

const NAV = [
  { href: '#features', label: 'What it does' },
  { href: '#teams', label: 'Teams and scripts' },
  { href: '#start', label: 'Use it or host it' },
]

const FEATURES = [
  {
    title: 'Your ending or a generated one',
    text: 'Choose the part after the slash, or leave it empty and get seven characters with no 0, 1, l or o to misread.',
  },
  {
    title: 'Clicks per day, and where from',
    text: 'Each link shows its clicks by day and the sites that sent them.',
  },
  {
    title: 'A QR code for every link',
    text: 'Download it as SVG or PNG, ready to print.',
  },
  {
    title: 'An end date and an off switch',
    text: 'Set the day a link stops working, or switch it off and on yourself.',
  },
  {
    title: 'Tags, search and CSV',
    text: 'Label links, find them by ending, target or title, and import or export them as CSV.',
  },
  {
    title: 'A look before the jump',
    text: 'Add a plus sign to any short link to see its target before you follow it.',
  },
  {
    title: 'History and restore',
    text: 'Every change to a link is kept, and a deleted link can be restored.',
  },
  {
    title: 'Sign-in you can tighten',
    text: 'Passwords are hashed with Argon2id and sign-in attempts are rate limited. Add two-factor codes, or single sign-on through an OpenID Connect provider.',
  },
]

const ROLES = ['Owner', 'Admin', 'Member', 'Viewer']

/** What each role may do, in the order of ROLES. */
const PERMISSIONS = [
  {
    action: 'See links, statistics and QR codes',
    allowed: [true, true, true, true],
  },
  { action: 'Create links and tags', allowed: [true, true, true, false] },
  { action: 'Change or delete any link', allowed: [true, true, false, false] },
  {
    action: 'Invite people and set their roles',
    allowed: [true, true, false, false],
  },
  {
    action: 'Rename or delete the organization',
    allowed: [true, false, false, false],
  },
]

/** The example request, against this server's own address: the API lives on `PUBLIC_URL`. */
const apiCall = (origin: string) => `curl ${origin}/api/v1/workspaces/1/links \\
  -H "Authorization: Bearer $HYWARP_TOKEN" \\
  -H "Content-Type: application/json" \\
  -d '{"target_url": "https://example.com/notes", "slug": "launch"}'`

const HERE = [
  'A personal workspace for your own links',
  'An organization for a team: start one, or join one by invitation',
  'Two-factor sign-in with an authenticator app',
  'API tokens for your scripts',
]

const SELF_HOSTED = [
  'One program for Linux, macOS and Windows, with this dashboard inside it',
  'SQLite or PostgreSQL, and nothing else to install',
  'A setup wizard in the browser on the first start',
  'Free software under the AGPL-3.0 license',
]

function Header() {
  return (
    <header className='border-b'>
      <div className={cn(SHELL, 'flex h-16 items-center gap-6')}>
        <Link to='/' className='flex items-center gap-2 text-lg font-semibold'>
          <Logo className='size-7' />
          {APP_NAME}
        </Link>
        <nav aria-label='On this page' className='hidden gap-1 lg:flex'>
          {NAV.map((item) => (
            <Button key={item.href} variant='ghost' asChild>
              <a href={item.href}>{item.label}</a>
            </Button>
          ))}
        </nav>
        <div className='ms-auto flex items-center gap-1'>
          <ThemeSwitch />
          <Button variant='ghost' asChild>
            <Link to={SIGN_IN_PATH}>Sign in</Link>
          </Button>
          <Button className='hidden sm:inline-flex' asChild>
            <Link to='/sign-up'>Create an account</Link>
          </Button>
        </div>
      </div>
    </header>
  )
}

// Dark stone in both themes: the `dark` class gives everything inside the
// dark palette, so the bronze glow and the cards read the same day or night.
function Hero() {
  const { shortHost } = useSiteHosts()
  return (
    <section className='dark relative isolate bg-background text-foreground'>
      <WarpField />
      <div
        className={cn(
          SHELL,
          'grid items-center gap-x-16 gap-y-12 py-14 min-[2200px]:min-h-[calc(80svh-4rem)] sm:py-20 lg:min-h-[calc(100svh-4rem)] lg:grid-cols-[minmax(0,1fr)_minmax(0,1.05fr)]'
        )}
      >
        <div>
          <h1 className='text-[clamp(2.5rem,6vw,6.5rem)] leading-[1.03] font-semibold tracking-tight text-balance'>
            Make a long link short.
          </h1>
          <p className='mt-6 max-w-2xl text-lg text-pretty text-muted-foreground lg:text-xl 2xl:text-2xl'>
            {APP_NAME} turns a web address into a short link, counts its clicks
            and draws its QR code. Use it on this server, or run your own copy:
            it is open source.
          </p>
          <div className='mt-8 flex flex-wrap gap-3'>
            <Button size='lg' asChild>
              <Link to='/sign-up'>Create an account</Link>
            </Button>
            <Button size='lg' variant='outline' asChild>
              <a href='#self-host'>Host it yourself</a>
            </Button>
          </div>
          <p className='mt-5 text-sm text-muted-foreground'>
            Have an account?{' '}
            <Link
              to={SIGN_IN_PATH}
              className='text-foreground underline underline-offset-4'
            >
              Sign in
            </Link>
          </p>
        </div>
        <figure className='mx-auto w-full max-w-xl lg:max-w-none'>
          <ProductShowcase host={shortHost} />
          <figcaption className='mt-4 text-center text-xs text-muted-foreground'>
            An example link, with sample numbers.
          </figcaption>
        </figure>
      </div>
    </section>
  )
}

function Features() {
  return (
    <section id='features' className={SECTION}>
      <div
        className={cn(
          SHELL,
          'grid gap-x-16 gap-y-10 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]'
        )}
      >
        <div className='lg:sticky lg:top-12 lg:self-start'>
          <h2 className={HEADING}>What a link can do</h2>
          <p className={LEAD}>
            A short link here is more than a redirect. You choose how it reads,
            when it stops, and you can see how it is used.
          </p>
        </div>
        <dl className='grid gap-x-10 sm:grid-cols-2'>
          {FEATURES.map((feature) => (
            <div key={feature.title} className='border-t py-6'>
              <dt className='text-lg font-medium'>{feature.title}</dt>
              <dd className='mt-2 text-pretty text-muted-foreground'>
                {feature.text}
              </dd>
            </div>
          ))}
        </dl>
      </div>
    </section>
  )
}

function Teams() {
  const { publicUrl } = useSiteHosts()
  return (
    <section id='teams' className={cn(SECTION, 'border-y bg-muted/50')}>
      <div className={SHELL}>
        <h2 className={HEADING}>For a team, or for a script</h2>
        <div className='mt-10 grid gap-x-16 gap-y-12 lg:grid-cols-2'>
          <div className='min-w-0'>
            <h3 className='text-xl font-medium'>Organizations with roles</h3>
            <p className='mt-2 max-w-xl text-pretty text-muted-foreground'>
              An organization shares its links among its members. People join by
              invitation only, in one of four roles.
            </p>
            {/* Scrolls on its own if a phone is narrower than the table */}
            <div className='mt-6 overflow-x-auto rounded-xl border bg-background'>
              <table className='w-full text-sm'>
                <caption className='sr-only'>
                  What each role in an organization may do
                </caption>
                <thead>
                  <tr className='border-b'>
                    <td />
                    {ROLES.map((role) => (
                      <th
                        key={role}
                        scope='col'
                        className='px-2 py-3 text-center text-xs font-medium sm:px-3 sm:text-sm'
                      >
                        {role}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {PERMISSIONS.map((permission) => (
                    <tr
                      key={permission.action}
                      className='border-b last:border-b-0'
                    >
                      <th
                        scope='row'
                        className='px-3 py-3 text-start font-normal sm:px-4'
                      >
                        {permission.action}
                      </th>
                      {permission.allowed.map((allowed, index) => (
                        <td key={ROLES[index]} className='px-2 py-3 sm:px-3'>
                          {allowed ? (
                            <Check
                              className='mx-auto size-4 text-primary'
                              aria-hidden='true'
                            />
                          ) : (
                            <Minus
                              className='mx-auto size-4 text-muted-foreground'
                              aria-hidden='true'
                            />
                          )}
                          <span className='sr-only'>
                            {allowed ? 'Yes' : 'No'}
                          </span>
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <p className='mt-3 text-sm text-muted-foreground'>
              A Member changes and deletes the links they created.
            </p>
          </div>
          <div className='min-w-0'>
            <h3 className='text-xl font-medium'>API tokens</h3>
            <p className='mt-2 max-w-xl text-pretty text-muted-foreground'>
              Create a personal token in the dashboard and make links from a
              script or a build job. The answer is the new link as JSON, with
              its short address.
            </p>
            <pre
              className='mt-6 overflow-x-auto rounded-xl border bg-background p-4 text-sm leading-relaxed'
              // Focusable, so the keyboard can scroll it sideways
              tabIndex={0}
              role='region'
              aria-label='An example request that creates a link'
            >
              <code>{apiCall(publicUrl)}</code>
            </pre>
            <p className='mt-3 text-sm text-muted-foreground'>
              The workspace number, destination and slug above are examples.
            </p>
          </div>
        </div>
      </div>
    </section>
  )
}

function PathList({ items }: { items: string[] }) {
  return (
    <ul className='mt-6 grid gap-3'>
      {items.map((item) => (
        <li key={item} className='flex gap-3'>
          <Check
            className='mt-1 size-4 shrink-0 text-primary'
            aria-hidden='true'
          />
          <span>{item}</span>
        </li>
      ))}
    </ul>
  )
}

const PATH_PANEL =
  'relative isolate flex flex-col overflow-hidden rounded-2xl border bg-background p-6 text-foreground sm:p-10'

function Start() {
  return (
    <section id='start' className={SECTION}>
      <div className={SHELL}>
        <h2 className={HEADING}>Two ways to use it</h2>
        <p className={LEAD}>
          Make your links on this server, or run {APP_NAME} on a server of your
          own. It is the same program either way.
        </p>
        <div className='mt-10 grid gap-6 lg:grid-cols-2'>
          <div className={PATH_PANEL}>
            <h3 className='text-2xl font-semibold tracking-tight'>
              Use this server
            </h3>
            <p className='mt-2 text-pretty text-muted-foreground'>
              Create an account here and start shortening links.
            </p>
            <PathList items={HERE} />
            <div className='mt-auto flex flex-wrap gap-3 pt-8'>
              <Button size='lg' asChild>
                <Link to='/sign-up'>Create an account</Link>
              </Button>
              <Button size='lg' variant='outline' asChild>
                <Link to={SIGN_IN_PATH}>Sign in</Link>
              </Button>
            </div>
          </div>
          <div id='self-host' className={cn(PATH_PANEL, 'dark scroll-mt-4')}>
            <WarpField />
            <h3 className='text-2xl font-semibold tracking-tight'>
              Host it yourself
            </h3>
            <p className='mt-2 text-pretty text-muted-foreground'>
              Download {APP_NAME}, start it, and your links live in your own
              database.
            </p>
            <PathList items={SELF_HOSTED} />
            <div className='mt-auto flex flex-wrap gap-3 pt-8'>
              <Button size='lg' asChild>
                <a href={SOURCE_URL} rel='noreferrer'>
                  Get it from GitHub
                  <ExternalLink aria-hidden='true' />
                </a>
              </Button>
              <Button size='lg' variant='outline' asChild>
                <a href={WEBSITE_URL} rel='noreferrer'>
                  hywarp.com
                  <ExternalLink aria-hidden='true' />
                </a>
              </Button>
            </div>
          </div>
        </div>
      </div>
    </section>
  )
}

function Footer() {
  const privacy = usePrivacyUrl()
  return (
    <footer className='border-t'>
      <div
        className={cn(
          SHELL,
          'flex flex-col gap-4 py-8 text-sm text-muted-foreground lg:flex-row lg:items-center'
        )}
      >
        <div className='flex items-center gap-2 font-medium text-foreground'>
          <Logo />
          {APP_NAME}
        </div>
        <p>Open source software under the AGPL-3.0 license.</p>
        <nav
          aria-label='Footer'
          className='-mx-3 flex flex-wrap items-center lg:ms-auto lg:me-0'
        >
          <Button variant='ghost' asChild>
            <a href={SOURCE_URL} rel='noreferrer'>
              Source code
            </a>
          </Button>
          <Button variant='ghost' asChild>
            <a href={WEBSITE_URL} rel='noreferrer'>
              hywarp.com
            </a>
          </Button>
          <Button variant='ghost' asChild>
            <Link to={SIGN_IN_PATH}>Sign in</Link>
          </Button>
          {privacy && (
            <Button variant='ghost' asChild>
              <a href={privacy}>Privacy</a>
            </Button>
          )}
        </nav>
      </div>
    </footer>
  )
}

export function Landing() {
  return (
    // A very wide screen shows the page a quarter larger, so the text keeps
    // its share of the screen; heights tied to the screen allow for that.
    <div className='flex min-h-svh flex-col min-[2200px]:min-h-[80svh] min-[2200px]:[zoom:1.25]'>
      <Header />
      <main className='flex-1'>
        <Hero />
        <Features />
        <Teams />
        <Start />
      </main>
      <Footer />
    </div>
  )
}
