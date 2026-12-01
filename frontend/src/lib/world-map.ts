import type { ClickShare } from '@/api/types'

/** Shades of bronze a country with clicks can take, lightest first. */
export const SHADES = 5

/**
 * The shade of a country with `clicks` when the most any country has is
 * `most`: 0 for none, else 1 to `SHADES` on a logarithmic scale, so one
 * busy country does not leave every other one in the lightest shade.
 */
export function shadeLevel(clicks: number, most: number): number {
  if (clicks <= 0) return 0
  if (most <= 1 || clicks >= most) return SHADES
  // A hair added, so exact powers land on their own step despite rounding.
  const level =
    1 + Math.floor(((SHADES - 1) * Math.log(clicks)) / Math.log(most) + 1e-9)
  return Math.min(SHADES, level)
}

/** One step of the legend: the clicks from `from` to `to` take shade `level`. */
export interface LegendStep {
  level: number
  from: number
  to: number
}

/** The steps of the legend for a map whose busiest country has `most` clicks; steps no count falls in are left out. */
export function shadeLegend(most: number): LegendStep[] {
  if (most < 1) return []
  // The first count of each shade, found by halving: the shade only grows
  // with the count.
  const starts: number[] = []
  for (let level = 1; level <= SHADES; level++) {
    let low = 1
    let high = most
    while (low < high) {
      const middle = Math.floor((low + high) / 2)
      if (shadeLevel(middle, most) >= level) high = middle
      else low = middle + 1
    }
    starts.push(low)
  }
  const steps: LegendStep[] = []
  starts.forEach((from, index) => {
    const level = index + 1
    const next = starts[index + 1]
    const to = next === undefined ? most : next - 1
    if (from <= to && shadeLevel(from, most) === level) {
      steps.push({ level, from, to })
    }
  })
  return steps
}

/** The radius of a city's dot, in map units: by area, so twice the clicks is twice the ink. */
export function cityRadius(
  clicks: number,
  most: number,
  smallest = 2.5,
  largest = 9
): number {
  if (most <= 0 || clicks <= 0) return smallest
  return smallest + (largest - smallest) * Math.sqrt(Math.min(1, clicks / most))
}

/**
 * Splits countries into those the map can draw and those it has no shape
 * for (small islands and city states at this scale), so the second can be
 * listed under the map instead of dropped.
 */
export function splitByShapes<T extends ClickShare>(
  shares: T[],
  shapes: ReadonlySet<string>
): { onMap: T[]; offMap: T[] } {
  const onMap: T[] = []
  const offMap: T[] = []
  for (const share of shares) {
    if (shapes.has(share.name)) onMap.push(share)
    else offMap.push(share)
  }
  return { onMap, offMap }
}

/** The cities that carry a place to draw them at. */
export function placedCities<
  T extends { lat?: number | null; lon?: number | null },
>(cities: T[]): (T & { lat: number; lon: number })[] {
  return cities.filter(
    (city): city is T & { lat: number; lon: number } =>
      typeof city.lat === 'number' &&
      typeof city.lon === 'number' &&
      Number.isFinite(city.lat) &&
      Number.isFinite(city.lon)
  )
}
