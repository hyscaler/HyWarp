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
import { useLinkAnalytics } from '@/hooks/use-links'
import { useLinkedWorkspace } from '@/hooks/use-workspace'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { AnalyticsBreakdown } from './components/analytics-breakdown'
import { AnalyticsChart } from './components/analytics-chart'
import { AnalyticsClicks } from './components/analytics-clicks'
import { AnalyticsRange } from './components/analytics-range'
import { LinkPage } from './components/link-page'

const route = getRouteApi('/_authenticated/links/$id/analytics')

function Figure({
  label,
  value,
  note,
}: {
  label: string
  value: number
  note?: string
}) {
  return (
    <div className='rounded-lg border bg-card p-4'>
      <dt className='text-sm text-muted-foreground'>{label}</dt>
      <dd className='mt-1 text-2xl font-semibold tabular-nums'>
        {value.toLocaleString()}
      </dd>
      {note && <dd className='mt-1 text-xs text-muted-foreground'>{note}</dd>}
    </div>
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
          <dl className='grid grid-cols-2 gap-3 lg:grid-cols-4'>
            <Figure
              label='Clicks in this range'
              value={data.range_clicks}
              note={`${data.total.toLocaleString()} since the link was made`}
            />
            <Figure label='By people' value={people} />
            <Figure
              label='By bots'
              value={data.range_bots}
              note='Crawlers, link previews and scripts'
            />
            {detail && (
              <Figure
                label='Visitors'
                value={detail.visitors}
                note='Different addresses and browsers'
              />
            )}
          </dl>

          <section aria-labelledby='clicks-over-time' className='grid gap-3'>
            <h2 id='clicks-over-time' className='text-lg font-semibold'>
              Clicks over time
            </h2>
            <AnalyticsChart series={data.series} />
          </section>

          <div className='grid gap-6 md:grid-cols-2 xl:grid-cols-3'>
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
              <>
                <AnalyticsBreakdown
                  title='Devices'
                  items={named(detail.devices, deviceName)}
                />
                <AnalyticsBreakdown
                  title='Operating systems'
                  items={named(detail.systems, String)}
                />
                <AnalyticsBreakdown
                  title='Browsers'
                  items={named(detail.browsers, String)}
                />
                <AnalyticsBreakdown
                  title='Screen sizes'
                  empty='No browser reported its screen in this range.'
                  items={detail.screens.map((screen) => ({
                    key: `${screen.width}x${screen.height}`,
                    label: `${screen.width} × ${screen.height}`,
                    clicks: screen.clicks,
                  }))}
                />
              </>
            )}
            {detail?.location && (
              <>
                <AnalyticsBreakdown
                  title='Countries'
                  empty='No click in this range has a known country.'
                  items={named(detail.countries, (code) => countryName(code))}
                />
                <AnalyticsBreakdown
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
              </>
            )}
          </div>

          {detail?.location_pending && (
            <p className='text-sm text-muted-foreground'>
              Countries and cities show once the location database has
              downloaded, usually within minutes of the server starting. Clicks
              made before then have no place.
            </p>
          )}
          {detail?.location_attribution === 'db-ip' && (
            <p className='text-sm text-muted-foreground'>
              <a
                href='https://db-ip.com'
                className='underline underline-offset-4'
                rel='noreferrer'
              >
                IP Geolocation by DB-IP
              </a>
            </p>
          )}

          {detail ? (
            <section aria-labelledby='recent-clicks' className='grid gap-3'>
              <div className='flex flex-wrap items-end justify-between gap-2'>
                <div>
                  <h2 id='recent-clicks' className='text-lg font-semibold'>
                    Recent clicks
                  </h2>
                  <p className='text-sm text-muted-foreground'>
                    Single clicks are deleted after {detail.retention_days}{' '}
                    days. The counts above stay. Visitors' addresses are never
                    shown.
                  </p>
                </div>
                <Button asChild variant='outline'>
                  <a href={linksApi.clicksExportUrl(id, range)} download>
                    <Download aria-hidden='true' /> Export as CSV
                  </a>
                </Button>
              </div>
              <AnalyticsClicks
                id={id}
                range={range}
                location={detail.location}
              />
            </section>
          ) : (
            <Alert role='note'>
              <AlertTitle>Detailed analytics are off</AlertTitle>
              <AlertDescription>
                <p>
                  This installation counts clicks per day and referring site,
                  and keeps nothing about visitors. Whoever runs it can set{' '}
                  <code>ANALYTICS_DETAILED=true</code> in its <code>.env</code>{' '}
                  file to keep a row per click: browser, device, screen size,
                  country and city. The visitor's address is kept to count
                  visitors by, and is never shown.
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
