import { getRouteApi } from '@tanstack/react-router'
import { Download } from 'lucide-react'
import { linksApi } from '@/api/links'
import type { ClickShare, DayRange } from '@/api/types'
import {
  countryName,
  deviceName,
  lastDays,
  rangeProblem,
  utcToday,
} from '@/lib/analytics'
import { cn } from '@/lib/utils'
import { useLinkAnalytics } from '@/hooks/use-links'
import { useLinkedWorkspace } from '@/hooks/use-workspace'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { LazyWorldMap } from '@/components/world-map'
import { AnalyticsBreakdown } from './components/analytics-breakdown'
import { AnalyticsChart } from './components/analytics-chart'
import { AnalyticsClicks } from './components/analytics-clicks'
import { AnalyticsRange } from './components/analytics-range'
import { LinkPage } from './components/link-page'

const route = getRouteApi('/_authenticated/links/$id/analytics')

type Figure = { label: string; value: number; note?: string }

/** The headline numbers of the range in one frame. */
function Figures({ items }: { items: Figure[] }) {
  return (
    <dl
      className={cn(
        'grid grid-cols-2 divide-border rounded-xl border bg-card max-sm:divide-y sm:divide-x',
        items.length === 4 ? 'sm:grid-cols-4' : 'sm:grid-cols-3'
      )}
    >
      {items.map((item, index) => (
        <div
          key={item.label}
          className={cn(
            'p-4 sm:p-5',
            index === 0 && items.length % 2 === 1 && 'max-sm:col-span-2'
          )}
        >
          <dt className='text-sm text-muted-foreground'>{item.label}</dt>
          <dd
            className={cn(
              'mt-1 font-semibold tabular-nums',
              index === 0 ? 'text-3xl sm:text-4xl' : 'text-2xl'
            )}
          >
            {item.value.toLocaleString()}
          </dd>
          {item.note && (
            <dd className='mt-0.5 text-xs text-muted-foreground'>
              {item.note}
            </dd>
          )}
        </div>
      ))}
    </dl>
  )
}

/** A titled part of the page. */
function Part({
  id,
  title,
  note,
  action,
  children,
}: {
  id: string
  title: string
  note?: React.ReactNode
  action?: React.ReactNode
  children: React.ReactNode
}) {
  return (
    <section aria-labelledby={id} className='grid gap-3'>
      <div className='flex flex-wrap items-end justify-between gap-2'>
        <div>
          <h2 id={id} className='text-lg font-semibold'>
            {title}
          </h2>
          {note && <p className='text-sm text-muted-foreground'>{note}</p>}
        </div>
        {action}
      </div>
      {children}
    </section>
  )
}

const named = (shares: ClickShare[], name: (value: string) => string) =>
  shares.map((share) => ({
    key: share.name,
    label: name(share.name),
    clicks: share.clicks,
  }))

/** A link's analytics: its clicks over a range of days and, where the installation keeps them, who clicked. */
export function LinkAnalytics({ id }: { id: number }) {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const today = utcToday()
  const to = search.to ?? today
  const range: DayRange = {
    from: search.from ?? lastDays(30, to).from,
    to,
  }
  const problem = rangeProblem(range)
  const analytics = useLinkAnalytics(id, problem ? null : range)
  const data = analytics.data
  // Opening a link of another workspace switches the dashboard to it; a
  // link the user may not see was never loaded.
  useLinkedWorkspace(data?.workspace_id)
  const detail = data?.detail ?? null
  const people = data ? data.range_clicks - data.range_bots : 0

  const figures: Figure[] = data
    ? [
        {
          label: 'Clicks in this range',
          value: data.range_clicks,
          note: `${data.total.toLocaleString()} since the link was made`,
        },
        { label: 'By people', value: people },
        {
          label: 'By bots',
          value: data.range_bots,
          note: 'Crawlers, link previews and scripts',
        },
      ]
    : []
  if (detail) {
    figures.push({
      label: 'Visitors',
      value: detail.visitors,
      note: 'Each address and browser once a day',
    })
  }

  return (
    <LinkPage
      wide
      title={data ? `Analytics of ${data.slug}` : 'Analytics'}
      description={data?.target_url}
      workspaceId={data?.workspace_id}
    >
      <AnalyticsRange
        key={`${range.from}/${range.to}`}
        range={range}
        today={today}
        onChange={(next) => navigate({ search: next })}
      />
      {analytics.isError && (
        <p role='alert' className='text-sm'>
          This link could not be loaded. It may have been deleted, or you may
          not be a member of its workspace.
        </p>
      )}
      {!problem && analytics.isPending && (
        <p className='text-sm text-muted-foreground'>Loading analytics...</p>
      )}
      {data && (
        <>
          {data.deleted && (
            <Badge variant='secondary'>This link is deleted</Badge>
          )}
          <Figures items={figures} />

          {detail?.location_pending && (
            <Part id='locations' title='Where people clicked'>
              <p className='rounded-xl border bg-card p-4 text-sm text-muted-foreground sm:p-5'>
                Countries and cities show once the location database has
                downloaded, usually within minutes of the server starting.
                Clicks made before then have no place.
              </p>
            </Part>
          )}
          {detail?.location && (
            <Part
              id='locations'
              title='Where people clicked'
              note='Countries and cities of the clicks by people, from their addresses.'
            >
              <div className='grid gap-5 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]'>
                <LazyWorldMap
                  countries={detail.countries_all}
                  cities={detail.cities}
                  label={`People's clicks per country from ${data.from} to ${data.to}`}
                />
                <div className='grid content-start gap-5 rounded-xl border bg-card p-4 sm:p-5'>
                  <AnalyticsBreakdown
                    bare
                    title='Countries'
                    empty='No click in this range has a known country.'
                    items={named(detail.countries, (code) => countryName(code))}
                  />
                  <AnalyticsBreakdown
                    bare
                    title='Cities'
                    empty='No click in this range has a known city.'
                    items={detail.cities.map((city) => ({
                      key: `${city.city}/${city.country}`,
                      label: city.country
                        ? `${city.city}, ${countryName(city.country)}`
                        : city.city,
                      clicks: city.clicks,
                    }))}
                  />
                </div>
              </div>
              {detail.location_attribution === 'db-ip' && (
                <p className='text-xs text-muted-foreground'>
                  <a
                    href='https://db-ip.com'
                    className='underline underline-offset-4'
                    rel='noreferrer'
                  >
                    IP Geolocation by DB-IP
                  </a>
                </p>
              )}
              {detail.location_attribution === 'maxmind' && (
                <p className='text-xs text-muted-foreground'>
                  This product includes GeoLite Data created by MaxMind,
                  available from{' '}
                  <a
                    href='https://www.maxmind.com'
                    className='underline underline-offset-4'
                    rel='noreferrer'
                  >
                    https://www.maxmind.com
                  </a>
                  .
                </p>
              )}
            </Part>
          )}

          <Part id='clicks-over-time' title='Clicks over time'>
            <AnalyticsChart series={data.series} />
          </Part>

          <Part id='sources' title='Where the clicks came from'>
            <div
              className={cn(
                'grid gap-5',
                detail && 'lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]'
              )}
            >
              <AnalyticsBreakdown
                title='Referrers'
                empty='No click in this range came from another site.'
                items={data.referrers.map((referrer) => ({
                  key: referrer.host,
                  label: referrer.host,
                  clicks: referrer.clicks,
                }))}
              />
              {detail && (
                <div className='grid gap-x-8 gap-y-5 rounded-xl border bg-card p-4 sm:grid-cols-2 sm:p-5'>
                  <AnalyticsBreakdown
                    bare
                    title='Devices'
                    items={named(detail.devices, deviceName)}
                  />
                  <AnalyticsBreakdown
                    bare
                    title='Operating systems'
                    items={named(detail.systems, String)}
                  />
                  <AnalyticsBreakdown
                    bare
                    title='Browsers'
                    items={named(detail.browsers, String)}
                  />
                  <AnalyticsBreakdown
                    bare
                    title='Screen sizes'
                    empty='No browser reported its screen in this range.'
                    items={detail.screens.map((screen) => ({
                      key: `${screen.width}x${screen.height}`,
                      label: `${screen.width} × ${screen.height}`,
                      clicks: screen.clicks,
                    }))}
                  />
                </div>
              )}
            </div>
          </Part>

          {detail ? (
            <Part
              id='recent-clicks'
              title='Recent clicks'
              note={`Single clicks are deleted after ${detail.retention_days} days. The counts above stay. Visitors' addresses are never shown.`}
              action={
                <Button asChild variant='outline'>
                  <a href={linksApi.clicksExportUrl(id, range)} download>
                    <Download aria-hidden='true' /> Export as CSV
                  </a>
                </Button>
              }
            >
              <AnalyticsClicks
                id={id}
                range={range}
                location={detail.location}
              />
            </Part>
          ) : (
            <Alert role='note'>
              <AlertTitle>Detailed analytics are off</AlertTitle>
              <AlertDescription>
                <p>
                  This installation counts clicks per day and referring site,
                  and keeps nothing about visitors. Whoever runs it can set{' '}
                  <code>ANALYTICS_DETAILED=true</code> in its <code>.env</code>{' '}
                  file to keep a row per click: browser, device, country, city
                  and, outside Europe, screen size. The visitor's address is
                  kept for a limited time and never shown.
                </p>
                <p>
                  Addresses are personal data in many countries. The deployment
                  guide (docs/DEPLOYMENT.md) says what to decide first.
                </p>
              </AlertDescription>
            </Alert>
          )}
        </>
      )}
    </LinkPage>
  )
}
