import { act, renderHook } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'
import { useIsMobile } from './use-mobile'

function stubMatchMedia(initial: boolean) {
  const listeners = new Set<() => void>()
  const state = { matches: initial }
  vi.stubGlobal(
    'matchMedia',
    vi.fn(() => ({
      get matches() {
        return state.matches
      },
      addEventListener: (_: string, cb: () => void) => listeners.add(cb),
      removeEventListener: (_: string, cb: () => void) => listeners.delete(cb),
    }))
  )
  return {
    listeners,
    set(matches: boolean) {
      state.matches = matches
      listeners.forEach((cb) => cb())
    },
  }
}

describe('useIsMobile', () => {
  it('follows the media query and unsubscribes', () => {
    const media = stubMatchMedia(false)
    const { result, unmount } = renderHook(useIsMobile)
    expect(result.current).toBe(false)
    act(() => media.set(true))
    expect(result.current).toBe(true)
    unmount()
    expect(media.listeners.size).toBe(0)
  })
})
