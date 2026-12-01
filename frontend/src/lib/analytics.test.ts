import { describe, expect, it } from 'vitest'
import {
  DAILY_BARS_MAX,
  MAX_RANGE_DAYS,
  addDays,
  agentName,
  chartBars,
  countryName,
  deviceName,
  isDay,
  lastDays,
  percent,
  periodChange,
  placeName,
  presetOf,
  rangeDays,
  rangeProblem,
  utcToday,
} from './analytics'

describe('days', () => {
  it('reads today in UTC, not in the local zone', () => {
    expect(utcToday(new Date('2023-11-14T23:59:59Z'))).toBe('2023-11-14')
    expect(utcToday(new Date('2023-11-15T00:00:00+05:30'))).toBe('2023-11-14')
    expect(utcToday()).toMatch(/^\d{4}-\d{2}-\d{2}$/)
  })

  it('takes only real calendar days', () => {
    expect(isDay('2024-02-29')).toBe(true)
    for (const text of [
      '2023-02-29',
      '2023-02-30',
      '2023-13-01',
      '2023-11-1',
      '2023-11-14T00:00',
      '14/11/2023',
      '',
    ]) {
      expect(isDay(text), text).toBe(false)
    }
  })

  it('counts days forwards and backwards across months and years', () => {
    expect(addDays('2024-02-28', 2)).toBe('2024-03-01')
    expect(addDays('2024-01-01', -1)).toBe('2023-12-31')
    expect(addDays('2023-11-14', 0)).toBe('2023-11-14')
    expect(addDays('soon', 3)).toBe('soon')
    expect(lastDays(30, '2023-11-14')).toEqual({
      from: '2023-10-16',
      to: '2023-11-14',
    })
    expect(lastDays(1, '2023-11-14')).toEqual({
      from: '2023-11-14',
      to: '2023-11-14',
    })
  })
})

describe('ranges', () => {
  it('count both ends', () => {
    expect(rangeDays({ from: '2023-11-14', to: '2023-11-14' })).toBe(1)
    expect(rangeDays({ from: '2022-11-14', to: '2023-11-14' })).toBe(366)
    expect(rangeDays({ from: '2023-11-15', to: '2023-11-14' })).toBe(0)
    expect(rangeDays({ from: '', to: '2023-11-14' })).toBeNull()
    expect(rangeDays({ from: '2023-11-14', to: 'x' })).toBeNull()
  })

  it('say what is wrong with one', () => {
    expect(rangeProblem({ from: '2023-11-14', to: '2023-11-14' })).toBeNull()
    expect(rangeProblem({ from: '2022-11-14', to: '2023-11-14' })).toBeNull()
    expect(rangeProblem({ from: '', to: '2023-11-14' })).toBe(
      'Choose both dates.'
    )
    expect(rangeProblem({ from: '2023-11-15', to: '2023-11-14' })).toBe(
      'Choose a start on or before the end.'
    )
    expect(rangeProblem({ from: '2022-11-13', to: '2023-11-14' })).toBe(
      `Choose at most ${MAX_RANGE_DAYS} days.`
    )
  })

  it('know the preset they are', () => {
    const today = '2023-11-14'
    expect(presetOf(lastDays(7, today), today)).toBe(7)
    expect(presetOf(lastDays(365, today), today)).toBe(365)
    expect(presetOf(lastDays(8, today), today)).toBeNull()
    // The same length, ending another day.
    expect(presetOf(lastDays(7, '2023-11-13'), today)).toBeNull()
    expect(presetOf({ from: 'x', to: today }, today)).toBeNull()
  })
})

describe('chartBars', () => {
  const days = (count: number) =>
    Array.from({ length: count }, (_, n) => ({
      day: addDays('2023-01-01', n),
      clicks: n + 1,
      bots: n % 2,
    }))

  it('draws a bar per day up to the limit', () => {
    expect(chartBars([])).toEqual([])
    const bars = chartBars(days(DAILY_BARS_MAX))
    expect(bars).toHaveLength(DAILY_BARS_MAX)
    expect(bars[1]).toEqual({ label: '2023-01-02', clicks: 2, bots: 1 })
  })

  it('draws a bar per week above it, the last one shorter', () => {
    const bars = chartBars(days(DAILY_BARS_MAX + 1))
    expect(bars).toHaveLength(14)
    expect(bars[0]).toEqual({
      label: '2023-01-01 to 2023-01-07',
      clicks: 28,
      bots: 3,
    })
    // 93 days are thirteen weeks and two days.
    expect(bars[13]).toEqual({
      label: '2023-04-02 to 2023-04-03',
      clicks: 92 + 93,
      bots: 1,
    })
    // A last week of one day is named by that day.
    const alone = chartBars(days(99))
    expect(alone[14]).toEqual({ label: '2023-04-09', clicks: 99, bots: 0 })
  })
})

describe('names', () => {
  it('give shares in whole percent', () => {
    expect(percent(1, 3)).toBe(33)
    expect(percent(2, 3)).toBe(67)
    expect(percent(5, 5)).toBe(100)
    expect(percent(0, 0)).toBe(0)
    expect(percent(3, 0)).toBe(0)
  })

  it('name countries in the reader language, or by their code', () => {
    expect(countryName('IN', 'en')).toBe('India')
    expect(countryName('DE', 'de')).toBe('Deutschland')
    expect(countryName('IN')).not.toBe('')
    // Not a region code at all.
    expect(countryName('Narnia', 'en')).toBe('Narnia')
    expect(countryName('', 'en')).toBe('')
  })

  it('name devices', () => {
    expect(['phone', 'tablet', 'desktop', 'other'].map(deviceName)).toEqual([
      'Phone',
      'Tablet',
      'Desktop',
      'Other',
    ])
    expect(deviceName('watch')).toBe('watch')
  })

  it('name what a click was made with, leaving out what is unknown', () => {
    const made = (device: string, system: string, browser: string) =>
      agentName({ device, system, browser })
    expect(made('phone', 'iOS', 'Safari')).toBe('Phone, iOS, Safari')
    expect(made('other', 'Android', 'Chrome')).toBe('Android, Chrome')
    expect(made('desktop', 'Linux', 'Other')).toBe('Desktop, Linux')
    expect(made('tablet', 'Other', 'Other')).toBe('Tablet')
    expect(made('other', 'Other', 'Other')).toBe('Unknown')
  })

  it('name the place of a click', () => {
    expect(placeName({ city: 'Bhubaneswar', country: 'IN' }, 'en')).toBe(
      'Bhubaneswar, India'
    )
    expect(placeName({ city: '', country: 'DE' }, 'en')).toBe('Germany')
    expect(placeName({ city: 'BadTown', country: '' }, 'en')).toBe('BadTown')
    expect(placeName({ city: '', country: '' })).toBe('')
  })
})

describe('periodChange', () => {
  it('compares a count with the period before', () => {
    expect(periodChange(5, 5)).toEqual({ kind: 'same' })
    expect(periodChange(0, 0)).toEqual({ kind: 'same' })
    expect(periodChange(3, 0)).toEqual({ kind: 'new' })
    expect(periodChange(15, 10)).toEqual({ kind: 'up', percent: 50 })
    expect(periodChange(5, 10)).toEqual({ kind: 'down', percent: 50 })
    expect(periodChange(0, 3)).toEqual({ kind: 'down', percent: 100 })
    expect(periodChange(2, 3)).toEqual({ kind: 'down', percent: 33 })
  })
})
