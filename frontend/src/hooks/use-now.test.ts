import { act, renderHook } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { NOW_TICK_MS, useNow } from './use-now'

describe('useNow', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.setSystemTime(new Date(1_700_000_000_000))
  })
  afterEach(() => vi.useRealTimers())

  it('moves on every minute', () => {
    const { result, unmount } = renderHook(() => useNow())
    expect(result.current).toBe(1_700_000_000)
    act(() => vi.advanceTimersByTime(NOW_TICK_MS))
    expect(result.current).toBe(1_700_000_060)
    unmount()
  })
})
