import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { SEARCH_DELAY_MS, useDebouncedValue } from './use-debounced-value'

describe('useDebouncedValue', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => vi.useRealTimers())

  it('settles once typing pauses', () => {
    const { result, rerender } = renderHook(
      ({ value }) => useDebouncedValue(value),
      { initialProps: { value: 'a' } }
    )
    expect(result.current).toBe('a')
    rerender({ value: 'ab' })
    act(() => vi.advanceTimersByTime(SEARCH_DELAY_MS - 1))
    rerender({ value: 'abc' })
    act(() => vi.advanceTimersByTime(SEARCH_DELAY_MS - 1))
    expect(result.current).toBe('a')
    act(() => vi.advanceTimersByTime(1))
    expect(result.current).toBe('abc')
  })

  it('takes another delay', () => {
    const { result, rerender } = renderHook(
      ({ value }) => useDebouncedValue(value, 50),
      { initialProps: { value: 1 } }
    )
    rerender({ value: 2 })
    act(() => vi.advanceTimersByTime(50))
    expect(result.current).toBe(2)
  })
})
