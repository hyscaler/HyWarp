import { fireEvent, render, screen } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ThemeProvider } from '@/context/theme-provider'
import { ThemeSwitch } from './theme-switch'

beforeEach(() => {
  vi.stubGlobal(
    'matchMedia',
    vi.fn(() => ({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }))
  )
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  )
  document.head.innerHTML = '<meta name="theme-color" content="#fff">'
})

describe('ThemeSwitch', () => {
  it('opens from the keyboard and offers the themes as a radio group', () => {
    render(
      <ThemeProvider>
        <ThemeSwitch />
      </ThemeProvider>
    )
    const meta = document.querySelector("meta[name='theme-color']")
    expect(meta?.getAttribute('content')).toBe('#ffffff')

    fireEvent.keyDown(screen.getByRole('button', { name: 'Toggle theme' }), {
      key: 'Enter',
    })
    const system = screen.getByRole('menuitemradio', { name: 'System' })
    expect(system.getAttribute('aria-checked')).toBe('true')
    const dark = screen.getByRole('menuitemradio', { name: 'Dark' })
    expect(dark.getAttribute('aria-checked')).toBe('false')

    fireEvent.click(dark)
    expect(document.documentElement.classList.contains('dark')).toBe(true)
    expect(meta?.getAttribute('content')).toBe('#0c0a09')
  })
})
