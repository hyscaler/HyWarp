import { useState } from 'react'
import { Link } from '@tanstack/react-router'
import { ArrowDownRight, ArrowUpRight, Plus, Upload } from 'lucide-react'
import type { WorkspaceSummary } from '@/api/types'
import { activityActor, describeActivity } from '@/lib/activity'
import { countryName, periodChange, percent } from '@/lib/analytics'
import { canCreateLinks, canEditProfile } from '@/lib/permissions'
import { cn } from '@/lib/utils'
import { workspaceName } from '@/lib/workspaces'
import { useLinks, useWorkspaceSummary } from '@/hooks/use-links'
import { useActivity } from '@/hooks/use-organizations'
import { useCurrentUser } from '@/hooks/use-session'
import { useWorkspace } from '@/hooks/use-workspace'
import { Button } from '@/components/ui/button'
import { WarpField } from '@/components/brand/warp'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { RelativeTime } from '@/components/relative-time'
import { CopyButton, ShortLinkText } from '@/components/short-link'
import { LazyWorldMap } from '@/components/world-map'
import { AnalyticsChart } from '@/features/links/components/analytics-chart'
import { StatusBadge } from '@/features/links/components/status-badge'

/** The ranges the dashboard offers, in days ending today. */
const RANGES = [7, 30, 90] as const
type Range = (typeof RANGES)[number]

/** Where a section of the dashboard sits: a card with a heading. */
function Panel({
  title,
  action,
  className,
  children,
  id,
}: {
  title: string
  id: string
  action?: React.ReactNode
  className?: string
  children: React.ReactNode
}) {
  return (
    <section
      aria-labelledby={id}
      className={cn('rounded-xl border bg-card p-4 sm:p-5', className)}
    >
      <div className='mb-3 flex items-center justify-between gap-3'>
        <h2 id={id} className='font-semibold'>
          {title}
        </h2>
        {action}
      </div>
      {children}
    </section>
  )
}

function RangeSwitch({
  value,
  onChange,
}: {
  value: Range
  onChange: (range: Range) => void
}) {
  return (
    <div
      role='group'
      aria-label='Days shown'
      className='inline-flex rounded-lg border p-0.5'
    >
      {RANGES.map((days) => (
        <button
          key={days}
          type='button'
          aria-pressed={days === value}
          onClick={() => onChange(days)}
          className={cn(
            'min-h-8 rounded-md px-3 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring pointer-coarse:min-h-11',
            days === value
              ? 'bg-primary font-medium text-primary-foreground'
              : 'text-muted-foreground hover:text-foreground'
          )}
        >
          {days} days
        </button>
      ))}
    </div>
  )
}

/** The headline: clicks in the range and how they compare with the days before. */
function Headline({
  summary,
  days,
}: {
  summary: WorkspaceSummary
  days: Range
}) {
  const change = periodChange(summary.range_clicks, summary.previous_clicks)
  let note: React.ReactNode
  if (change.kind === 'same') {
    note = `The same as the ${days} days before`
  } else if (change.kind === 'new') {
    note = `None in the ${days} days before`
  } else {
    const Icon = change.kind === 'up' ? ArrowUpRight : ArrowDownRight
    note = (
      <>
        <Icon aria-hidden='true' className='size-4 text-primary' />
        {change.percent}% {change.kind === 'up' ? 'more' : 'fewer'} than the{' '}
        {days} days before
      </>
    )
  }
  return (
    <div>
      <p className='text-sm text-muted-foreground'>
        Clicks in the last {days} days
      </p>
      <p className='mt-1 text-5xl font-semibold tracking-tight tabular-nums sm:text-6xl'>
        {summary.range_clicks.toLocaleString()}
      </p>
      <p className='mt-2 flex items-center gap-1 text-sm text-muted-foreground'>
        {note}
      </p>
    </div>
  )
}

function Figures({ summary }: { summary: WorkspaceSummary }) {
  const people = summary.range_clicks - summary.range_bots
  const items: { label: string; value: number; note: string }[] = [
    {
      label: 'Links',
      value: summary.links,
      note: 'Live in this workspace',
    },
    {
      label: 'By people',
      value: people,
      note: `${percent(people, summary.range_clicks)}% of the clicks`,
    },
    {
      label: 'By bots',
      value: summary.range_bots,
      note: 'Crawlers, link previews and scripts',
    },
  ]
  if (summary.visitors !== null) {
    items.push({
      label: 'Visitors',
      value: summary.visitors,
      note: 'Each address and browser once a day',
    })
  }
  return (
    <dl
      className={cn(
        'grid grid-cols-2 divide-border rounded-xl border bg-card max-sm:divide-y sm:divide-x',
        items.length === 4 ? 'sm:grid-cols-4' : 'sm:grid-cols-3'
      )}
    >
      {items.map((item) => (
        <div key={item.label} className='p-4 sm:p-5'>
          <dt className='text-sm text-muted-foreground'>{item.label}</dt>
          <dd className='mt-1 text-2xl font-semibold tabular-nums'>
            {item.value.toLocaleString()}
          </dd>
          <dd className='mt-0.5 text-xs text-muted-foreground'>{item.note}</dd>
        </div>
      ))}
    </dl>
  )
}

function TopLinks({
  summary,
  days,
}: {
  summary: WorkspaceSummary
  days: Range
}) {
  const most = Math.max(1, ...summary.top_links.map((link) => link.clicks))
  return (
    <Panel
      id='top-links'
      title='Most clicked'
      action={
        <span className='text-xs text-muted-foreground'>Last {days} days</span>
      }
    >
      {summary.top_links.length === 0 ? (
        <p className='text-sm text-muted-foreground'>
          No link was clicked in the last {days} days.
        </p>
      ) : (
        <ol className='grid gap-3'>
          {summary.top_links.map((link) => (
            <li key={link.id} className='grid gap-1'>
              <div className='flex items-baseline justify-between gap-3'>
                <Link
                  to='/links/$id/analytics'
                  params={{ id: String(link.id) }}
                  className='min-w-0 truncate rounded-sm text-sm outline-none hover:underline focus-visible:ring-2 focus-visible:ring-ring'
                >
                  <ShortLinkText url={link.short_url} />
                  {link.title && (
                    <span className='ms-2 text-muted-foreground'>
                      {link.title}
                    </span>
                  )}
                </Link>
                <span className='shrink-0 text-sm tabular-nums'>
                  {link.clicks.toLocaleString()}
                </span>
              </div>
              <span aria-hidden='true' className='h-1.5 rounded-full bg-muted'>
                <span
                  className='block h-full rounded-full bg-primary'
                  style={{ width: `${(link.clicks / most) * 100}%` }}
                />
              </span>
            </li>
          ))}
        </ol>
      )}
    </Panel>
  )
}

function RecentLinks({ workspaceId }: { workspaceId: number }) {
  const links = useLinks(workspaceId, '', '', 1, 5)
  return (
    <Panel
      id='recent-links'
      title='Newest links'
      action={
        <Button variant='link' size='sm' asChild className='h-auto p-0'>
          <Link to='/links'>All links</Link>
        </Button>
      }
    >
      {links.isPending && (
        <p className='text-sm text-muted-foreground'>Loading links...</p>
      )}
      {links.isError && (
        <p className='text-sm'>The links could not be loaded.</p>
      )}
      {links.data && (
        <ul className='-mx-2 grid'>
          {links.data.items.map((link) => (
            <li
              key={link.id}
              className='flex items-center gap-2 rounded-md px-2 py-1.5 hover:bg-muted/50'
            >
              <div className='min-w-0 flex-1'>
                <Link
                  to='/links/$id/analytics'
                  params={{ id: String(link.id) }}
                  className='block truncate rounded-sm text-sm outline-none hover:underline focus-visible:ring-2 focus-visible:ring-ring'
                >
                  <ShortLinkText url={link.short_url} />
                </Link>
                <div className='flex items-center gap-2 text-xs text-muted-foreground'>
                  <StatusBadge status={link.status} />
                  <RelativeTime seconds={link.created_at} />
                </div>
              </div>
              <CopyButton
                text={link.short_url}
                label={`Copy ${link.short_url}`}
              />
            </li>
          ))}
        </ul>
      )}
    </Panel>
  )
}

function RecentActivity({ organizationId }: { organizationId: number }) {
  const activity = useActivity(organizationId, 1, 6, true)
  const items = activity.data?.items ?? []
  return (
    <Panel
      id='recent-activity'
      title='Recent activity'
      action={
        <Button variant='link' size='sm' asChild className='h-auto p-0'>
          <Link to='/organization' search={{ tab: 'activity' }}>
            All activity
          </Link>
        </Button>
      }
    >
      {activity.isPending && (
        <p className='text-sm text-muted-foreground'>Loading activity...</p>
      )}
      {activity.isError && (
        <p className='text-sm'>The activity could not be loaded.</p>
      )}
      {activity.data && items.length === 0 && (
        <p className='text-sm text-muted-foreground'>
          Nothing has happened here yet.
        </p>
      )}
      {items.length > 0 && (
        <ol className='grid gap-2.5 text-sm'>
          {items.map((event) => (
            <li key={event.id} className='flex items-baseline gap-3'>
              <span className='min-w-0 flex-1 wrap-anywhere'>
                <span className='font-medium'>{activityActor(event)}</span>{' '}
                <span className='text-muted-foreground'>
                  {describeActivity(event)}
                </span>
              </span>
              <RelativeTime
                seconds={event.created_at}
                className='shrink-0 text-xs text-muted-foreground'
              />
            </li>
          ))}
        </ol>
      )}
    </Panel>
  )
}

function Countries({
  summary,
  days,
}: {
  summary: WorkspaceSummary
  days: Range
}) {
  const countries = summary.countries ?? []
  const top = countries.slice(0, 8)
  const whole = countries.reduce((sum, share) => sum + share.clicks, 0)
  return (
    <Panel
      id='countries'
      title='Where people clicked'
      action={
        <span className='text-xs text-muted-foreground'>Last {days} days</span>
      }
    >
      <div className='grid gap-5 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]'>
        <LazyWorldMap
          countries={countries}
          label={`People's clicks per country in the last ${days} days`}
        />
        {top.length === 0 ? (
          <p className='text-sm text-muted-foreground'>
            No click by a person in this range has a known country.
          </p>
        ) : (
          <ol className='grid content-start gap-2 text-sm'>
            {top.map((share) => (
              <li
                key={share.name}
                className='flex items-baseline justify-between gap-3'
              >
                <span className='truncate'>{countryName(share.name)}</span>
                <span className='tabular-nums'>
                  {share.clicks.toLocaleString()}{' '}
                  <span className='text-muted-foreground'>
                    {percent(share.clicks, whole)}%
                  </span>
                </span>
              </li>
            ))}
          </ol>
        )}
      </div>
    </Panel>
  )
}

/** What a new workspace shows instead of figures: what to do first. */
function FirstSteps({ creates }: { creates: boolean }) {
  return (
    <div className='max-w-xl'>
      <h2 className='text-2xl font-semibold tracking-tight sm:text-3xl'>
        {creates ? 'Make your first short link' : 'No links here yet'}
      </h2>
      <p className='mt-3 text-muted-foreground'>
        {creates
          ? 'Paste a long address and get a short one to share. Its clicks, the sites that sent them and its QR code show up here.'
          : 'You are a viewer in this workspace. Its links and their clicks show up here once a member makes one.'}
      </p>
      {creates && (
        <div className='mt-6 flex flex-wrap gap-3'>
          <Button size='lg' asChild>
            <Link to='/links/new'>
              <Plus aria-hidden='true' /> New link
            </Link>
          </Button>
          <Button size='lg' variant='outline' asChild>
            <Link to='/links'>
              <Upload aria-hidden='true' /> Import from CSV
            </Link>
          </Button>
        </div>
      )}
    </div>
  )
}

/** The selected workspace at a glance: its clicks, links, places and changes. */
export function Dashboard() {
  const user = useCurrentUser()
  const { current: workspace, isError } = useWorkspace()
  const [days, setDays] = useState<Range>(30)
  const summary = useWorkspaceSummary(workspace?.id, days)
  const data = summary.data
  const creates = workspace !== null && canCreateLinks(workspace.role)
  const empty =
    data !== undefined && data.links === 0 && data.range_clicks === 0
  const firstName = user?.name.trim().split(/\s+/)[0]

  return (
    <>
      <AppHeader />
      <Main className='flex flex-col gap-5 sm:gap-6'>
        <h1 className='sr-only'>Dashboard</h1>
        {isError && (
          <p role='alert' className='text-sm'>
            Your workspaces could not be loaded. Reload the page to try again.
          </p>
        )}
        <section
          aria-label={workspace ? workspaceName(workspace) : 'Your workspace'}
          className='dark relative isolate overflow-hidden rounded-2xl bg-background text-foreground'
        >
          <WarpField />
          <div className='grid gap-8 p-5 sm:p-8 lg:grid-cols-[minmax(0,2fr)_minmax(0,3fr)] lg:items-end lg:gap-10'>
            <div className='flex flex-col gap-6'>
              <div>
                <p className='text-sm text-muted-foreground'>
                  {firstName ? `Hello, ${firstName}` : 'Hello'}
                </p>
                <p className='text-lg font-medium'>
                  {workspace ? workspaceName(workspace) : 'Your workspace'}
                  {workspace?.kind === 'organization' && (
                    <span className='ms-2 text-sm font-normal text-muted-foreground capitalize'>
                      {workspace.role}
                    </span>
                  )}
                </p>
              </div>
              {summary.isPending && workspace && (
                <p className='text-sm text-muted-foreground'>
                  Loading the figures...
                </p>
              )}
              {summary.isError && (
                <p role='alert' className='text-sm'>
                  The figures could not be loaded. Reload the page to try again.
                </p>
              )}
              {data && !empty && <Headline summary={data} days={days} />}
              {data && empty && <FirstSteps creates={creates} />}
              {data && !empty && creates && (
                <div className='flex flex-wrap gap-3'>
                  <Button asChild>
                    <Link to='/links/new'>
                      <Plus aria-hidden='true' /> New link
                    </Link>
                  </Button>
                  <Button variant='outline' asChild>
                    <Link to='/links'>All links</Link>
                  </Button>
                </div>
              )}
            </div>
            {data && !empty && (
              <div className='flex flex-col gap-3'>
                <div className='flex justify-end'>
                  <RangeSwitch value={days} onChange={setDays} />
                </div>
                <AnalyticsChart
                  series={data.series}
                  empty='Share a link, or choose a longer range.'
                  className='bg-card/70'
                />
              </div>
            )}
          </div>
        </section>

        {data && !empty && workspace && (
          <>
            <Figures summary={data} />
            <div className='grid gap-5 lg:grid-cols-2'>
              <TopLinks summary={data} days={days} />
              <RecentLinks workspaceId={workspace.id} />
            </div>
            {data.countries !== null && (
              <Countries summary={data} days={days} />
            )}
          </>
        )}
        {workspace?.kind === 'organization' &&
          canEditProfile(workspace.role) && (
            <RecentActivity organizationId={workspace.id} />
          )}
      </Main>
    </>
  )
}
