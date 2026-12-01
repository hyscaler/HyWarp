import { useEffect, useId, useMemo, useRef, useState } from 'react'
import { geoNaturalEarth1, geoPath } from 'd3-geo'
import { select } from 'd3-selection'
import {
  zoom as d3Zoom,
  type ZoomBehavior,
  zoomIdentity,
  type ZoomTransform,
} from 'd3-zoom'
import { Maximize, Minus, Plus } from 'lucide-react'
import { feature } from 'topojson-client'
import type { GeometryCollection, Topology } from 'topojson-specification'
import shapes from '@/assets/world/countries-110m.json'
import type { CityShare, ClickShare } from '@/api/types'
import { countryName } from '@/lib/analytics'
import { cn } from '@/lib/utils'
import {
  cityRadius,
  placedCities,
  shadeLegend,
  shadeLevel,
  splitByShapes,
} from '@/lib/world-map'
import { Button } from '@/components/ui/button'

// Natural Earth's 1:110m countries (public domain), through world-atlas
// (ISC), keyed by ISO 3166-1 alpha-2 like the API's countries. Drawn once
// per page load: the shapes never change.
const WIDTH = 960
const HEIGHT = 470
const topology = shapes as unknown as Topology<{
  countries: GeometryCollection
}>
const COUNTRIES = feature(topology, topology.objects.countries).features
const PROJECTION = geoNaturalEarth1().fitExtent(
  [
    [4, 4],
    [WIDTH - 4, HEIGHT - 4],
  ],
  { type: 'FeatureCollection', features: COUNTRIES }
)
const PATH = geoPath(PROJECTION)
const DRAWN = COUNTRIES.map((country) => ({
  code: typeof country.id === 'string' ? country.id : '',
  d: PATH(country) ?? '',
}))
const CODES: ReadonlySet<string> = new Set(
  DRAWN.map((country) => country.code).filter(Boolean)
)

/** The bronze of each shade, mixed from the theme's primary and card colours. */
const SHADE_FILL = [
  'color-mix(in oklab, var(--muted-foreground) 16%, var(--card))',
  'color-mix(in oklab, var(--primary) 22%, var(--card))',
  'color-mix(in oklab, var(--primary) 42%, var(--card))',
  'color-mix(in oklab, var(--primary) 62%, var(--card))',
  'color-mix(in oklab, var(--primary) 82%, var(--card))',
  'var(--primary)',
]

const ZOOM_MAX = 8
const PAN_STEP = 60

type Focused = { name: string; clicks: number } | null

const clicksText = (clicks: number) =>
  `${clicks.toLocaleString()} ${clicks === 1 ? 'click' : 'clicks'}`

/**
 * People's clicks on a world map: countries shaded by their clicks on a
 * logarithmic bronze scale, and cities as dots sized by theirs when the
 * server places them. Wheel, pinch and drag zoom and pan it; so do the
 * buttons, and the arrow, plus and minus keys once it has focus. Nothing
 * animates. The lists beside it carry the same numbers in words.
 */
export function WorldMap({
  countries,
  cities = [],
  label,
  className,
}: {
  countries: ClickShare[]
  cities?: CityShare[]
  /** What the map shows, for screen readers and as its title. */
  label: string
  className?: string
}) {
  const svg = useRef<SVGSVGElement>(null)
  const behavior = useRef<ZoomBehavior<SVGSVGElement, unknown> | null>(null)
  const [transform, setTransform] = useState<ZoomTransform>(zoomIdentity)
  const [focused, setFocused] = useState<Focused>(null)
  const ids = useId()

  const { onMap, offMap } = useMemo(
    () => splitByShapes(countries, CODES),
    [countries]
  )
  const clicksOf = useMemo(
    () => new Map(onMap.map((share) => [share.name, share.clicks])),
    [onMap]
  )
  const most = Math.max(0, ...onMap.map((share) => share.clicks))
  const legend = shadeLegend(most)
  const dots = placedCities(cities)
  const mostInCity = Math.max(0, ...dots.map((city) => city.clicks))

  useEffect(() => {
    const element = svg.current
    if (!element) return
    const zoomer = d3Zoom<SVGSVGElement, unknown>()
      .scaleExtent([1, ZOOM_MAX])
      .translateExtent([
        [0, 0],
        [WIDTH, HEIGHT],
      ])
      .extent([
        [0, 0],
        [WIDTH, HEIGHT],
      ])
      .on('zoom', (event: { transform: ZoomTransform }) =>
        setTransform(event.transform)
      )
    behavior.current = zoomer
    const selection = select(element)
    selection.call(zoomer)
    return () => {
      selection.on('.zoom', null)
    }
  }, [])

  // No transitions: a change of zoom shows at once, for reduced motion too.
  const act = (change: (z: ZoomBehavior<SVGSVGElement, unknown>) => void) => {
    if (svg.current && behavior.current) change(behavior.current)
  }
  const zoomBy = (factor: number) =>
    act((z) => z.scaleBy(select(svg.current as SVGSVGElement), factor))
  const panBy = (x: number, y: number) =>
    act((z) =>
      z.translateBy(
        select(svg.current as SVGSVGElement),
        x / transform.k,
        y / transform.k
      )
    )
  const reset = () =>
    act((z) => z.transform(select(svg.current as SVGSVGElement), zoomIdentity))

  function onKeyDown(event: React.KeyboardEvent<SVGSVGElement>) {
    const keys: Record<string, () => void> = {
      ArrowLeft: () => panBy(PAN_STEP, 0),
      ArrowRight: () => panBy(-PAN_STEP, 0),
      ArrowUp: () => panBy(0, PAN_STEP),
      ArrowDown: () => panBy(0, -PAN_STEP),
      '+': () => zoomBy(1.5),
      '=': () => zoomBy(1.5),
      '-': () => zoomBy(1 / 1.5),
      '0': reset,
    }
    const run = keys[event.key]
    if (run) {
      event.preventDefault()
      run()
    }
  }

  const readout = focused
    ? `${focused.name}: ${clicksText(focused.clicks)}`
    : onMap.length > 0
      ? 'Point at or tab to a country to see its clicks.'
      : 'No click in this range has a known country.'

  return (
    <div className={cn('grid content-start gap-2', className)}>
      <div className='relative overflow-hidden rounded-lg border bg-card'>
        <svg
          ref={svg}
          viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
          role='group'
          aria-labelledby={`${ids}-title`}
          aria-describedby={`${ids}-keys`}
          tabIndex={0}
          onKeyDown={onKeyDown}
          className='block h-auto w-full cursor-grab touch-none outline-none select-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset active:cursor-grabbing'
        >
          <title id={`${ids}-title`}>{label}</title>
          <g transform={transform.toString()}>
            {DRAWN.map((country, index) => {
              const clicks = clicksOf.get(country.code) ?? 0
              const name = country.code ? countryName(country.code) : ''
              const shown = clicks > 0
              return (
                <path
                  key={country.code || `shape-${index}`}
                  d={country.d}
                  fill={SHADE_FILL[shadeLevel(clicks, most)]}
                  stroke='var(--card)'
                  strokeWidth={0.6}
                  vectorEffect='non-scaling-stroke'
                  tabIndex={shown ? 0 : undefined}
                  role={shown ? 'img' : undefined}
                  aria-label={
                    shown ? `${name}: ${clicksText(clicks)}` : undefined
                  }
                  aria-hidden={shown ? undefined : true}
                  className={cn(
                    'outline-none',
                    shown &&
                      'cursor-pointer hover:brightness-110 focus-visible:stroke-foreground focus-visible:[stroke-width:2]'
                  )}
                  onPointerEnter={() =>
                    setFocused(shown ? { name, clicks } : null)
                  }
                  onPointerLeave={() => setFocused(null)}
                  onFocus={() => setFocused({ name, clicks })}
                  onBlur={() => setFocused(null)}
                />
              )
            })}
            {dots.map((city) => {
              const point = PROJECTION([city.lon, city.lat])
              if (!point) return null
              const place = city.country
                ? `${city.city}, ${countryName(city.country)}`
                : city.city
              return (
                <circle
                  key={`${city.city}/${city.country}`}
                  cx={point[0]}
                  cy={point[1]}
                  r={cityRadius(city.clicks, mostInCity) / transform.k}
                  fill='var(--foreground)'
                  fillOpacity={0.7}
                  stroke='var(--card)'
                  strokeWidth={1}
                  vectorEffect='non-scaling-stroke'
                  tabIndex={0}
                  role='img'
                  aria-label={`${place}: ${clicksText(city.clicks)}`}
                  className='cursor-pointer outline-none focus-visible:stroke-ring'
                  onPointerEnter={() =>
                    setFocused({ name: place, clicks: city.clicks })
                  }
                  onPointerLeave={() => setFocused(null)}
                  onFocus={() =>
                    setFocused({ name: place, clicks: city.clicks })
                  }
                  onBlur={() => setFocused(null)}
                />
              )
            })}
          </g>
        </svg>
        <div className='absolute end-2 top-2 flex flex-col gap-1'>
          <Button
            variant='outline'
            size='icon'
            className='size-8 bg-card/90 pointer-coarse:size-11'
            aria-label='Zoom in'
            disabled={transform.k >= ZOOM_MAX}
            onClick={() => zoomBy(1.5)}
          >
            <Plus aria-hidden='true' />
          </Button>
          <Button
            variant='outline'
            size='icon'
            className='size-8 bg-card/90 pointer-coarse:size-11'
            aria-label='Zoom out'
            disabled={transform.k <= 1}
            onClick={() => zoomBy(1 / 1.5)}
          >
            <Minus aria-hidden='true' />
          </Button>
          <Button
            variant='outline'
            size='icon'
            className='size-8 bg-card/90 pointer-coarse:size-11'
            aria-label='Show the whole world'
            disabled={
              transform.k === 1 && transform.x === 0 && transform.y === 0
            }
            onClick={reset}
          >
            <Maximize aria-hidden='true' />
          </Button>
        </div>
      </div>
      <p aria-live='polite' className='min-h-5 text-sm font-medium'>
        {readout}
      </p>
      <div className='flex flex-wrap items-center justify-between gap-x-6 gap-y-2 text-xs text-muted-foreground'>
        <span id={`${ids}-keys`}>
          Drag or use the arrow keys to move, the wheel, a pinch or plus and
          minus to zoom.
        </span>
        {legend.length > 0 && (
          <span className='flex flex-wrap items-center gap-x-3 gap-y-1'>
            <span className='flex items-center gap-1.5'>
              <span
                aria-hidden='true'
                className='size-3 rounded-sm border'
                style={{ background: SHADE_FILL[0] }}
              />
              None
            </span>
            {legend.map((step) => (
              <span key={step.level} className='flex items-center gap-1.5'>
                <span
                  aria-hidden='true'
                  className='size-3 rounded-sm'
                  style={{ background: SHADE_FILL[step.level] }}
                />
                <span className='tabular-nums'>
                  {step.from === step.to
                    ? step.from.toLocaleString()
                    : `${step.from.toLocaleString()} to ${step.to.toLocaleString()}`}
                </span>
              </span>
            ))}
          </span>
        )}
      </div>
      {offMap.length > 0 && (
        <p className='text-xs text-muted-foreground'>
          Too small for this map:{' '}
          {offMap
            .map(
              (share) =>
                `${countryName(share.name)} (${share.clicks.toLocaleString()})`
            )
            .join(', ')}
          .
        </p>
      )}
    </div>
  )
}

export default WorldMap
