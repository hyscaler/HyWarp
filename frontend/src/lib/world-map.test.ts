import { describe, expect, it } from 'vitest'
import {
  SHADES,
  cityRadius,
  placedCities,
  shadeLegend,
  shadeLevel,
  splitByShapes,
} from './world-map'

describe('shadeLevel', () => {
  it('leaves countries without clicks unshaded', () => {
    expect(shadeLevel(0, 10)).toBe(0)
    expect(shadeLevel(-1, 10)).toBe(0)
  })

  it('gives the busiest country the darkest shade', () => {
    expect(shadeLevel(10, 10)).toBe(SHADES)
    expect(shadeLevel(1, 1)).toBe(SHADES)
    expect(shadeLevel(12, 10)).toBe(SHADES)
  })

  it('steps up on a logarithmic scale', () => {
    expect(shadeLevel(1, 10_000)).toBe(1)
    expect(shadeLevel(9, 10_000)).toBe(1)
    expect(shadeLevel(10, 10_000)).toBe(2)
    expect(shadeLevel(100, 10_000)).toBe(3)
    expect(shadeLevel(1_000, 10_000)).toBe(4)
    expect(shadeLevel(9_999, 10_000)).toBe(4)
  })
})

describe('shadeLegend', () => {
  it('has no steps without clicks', () => {
    expect(shadeLegend(0)).toEqual([])
  })

  it('covers every count from one to the most, once', () => {
    expect(shadeLegend(10_000)).toEqual([
      { level: 1, from: 1, to: 9 },
      { level: 2, from: 10, to: 99 },
      { level: 3, from: 100, to: 999 },
      { level: 4, from: 1_000, to: 9_999 },
      { level: 5, from: 10_000, to: 10_000 },
    ])
    for (const most of [1, 2, 3, 7, 16, 81, 250, 1_234]) {
      const steps = shadeLegend(most)
      expect(steps[0].from).toBe(1)
      expect(steps[steps.length - 1]).toMatchObject({ to: most, level: 5 })
      steps.forEach((step, index) => {
        expect(step.from).toBeLessThanOrEqual(step.to)
        expect(shadeLevel(step.from, most)).toBe(step.level)
        expect(shadeLevel(step.to, most)).toBe(step.level)
        if (index > 0) expect(step.from).toBe(steps[index - 1].to + 1)
      })
    }
  })

  it('leaves out steps no count falls in', () => {
    expect(shadeLegend(1)).toEqual([{ level: 5, from: 1, to: 1 }])
    expect(shadeLegend(2)).toEqual([
      { level: 1, from: 1, to: 1 },
      { level: 5, from: 2, to: 2 },
    ])
  })
})

describe('cityRadius', () => {
  it('grows with the square root of the clicks', () => {
    expect(cityRadius(0, 10)).toBe(2.5)
    expect(cityRadius(3, 0)).toBe(2.5)
    expect(cityRadius(10, 10)).toBe(9)
    expect(cityRadius(20, 10)).toBe(9)
    expect(cityRadius(25, 100, 0, 10)).toBe(5)
  })
})

describe('splitByShapes', () => {
  it('keeps countries without a shape for a list', () => {
    const shares = [
      { name: 'IN', clicks: 3 },
      { name: 'SG', clicks: 2 },
      { name: 'DE', clicks: 1 },
    ]
    expect(splitByShapes(shares, new Set(['IN', 'DE']))).toEqual({
      onMap: [shares[0], shares[2]],
      offMap: [shares[1]],
    })
  })
})

describe('placedCities', () => {
  it('keeps the cities with a place', () => {
    const cities = [
      { city: 'A', lat: 20.3, lon: 85.8 },
      { city: 'B' },
      { city: 'C', lat: null, lon: 2 },
      { city: 'D', lat: Number.NaN, lon: 2 },
      { city: 'E', lat: 0, lon: 0 },
    ]
    expect(placedCities(cities).map((city) => city.city)).toEqual(['A', 'E'])
  })
})
