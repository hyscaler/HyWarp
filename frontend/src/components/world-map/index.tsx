import { lazy, Suspense } from 'react'
import type { CityShare, ClickShare } from '@/api/types'

// The shapes and the map code load with the first page that shows a map,
// so other pages do not carry them.
const WorldMapChunk = lazy(() => import('./world-map'))

/** The world map of clicks, loaded when first shown. */
export function LazyWorldMap(props: {
  countries: ClickShare[]
  cities?: CityShare[]
  label: string
  className?: string
}) {
  return (
    <Suspense
      fallback={
        <div className='flex aspect-[96/47] items-center justify-center rounded-lg border bg-card text-sm text-muted-foreground'>
          Loading the map...
        </div>
      }
    >
      <WorldMapChunk {...props} />
    </Suspense>
  )
}
