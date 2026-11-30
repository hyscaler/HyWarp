import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { ProductShowcase } from './product-showcase'

describe('ProductShowcase', () => {
  it('is hidden from screen readers as a whole', () => {
    const { container } = render(<ProductShowcase className='max-w-md' />)
    const root = container.firstElementChild
    expect(root?.getAttribute('aria-hidden')).toBe('true')
    expect(root?.classList.contains('max-w-md')).toBe(true)
    expect(screen.queryByRole('img')).toBeNull()
  })

  it('shows a sample link on example names only', () => {
    const { container } = render(<ProductShowcase />)
    expect(container.textContent).toContain('go.example.com/launch')
    expect(container.textContent).toContain('qr-launch.svg')
    const hosts = container.textContent?.match(/[a-z.]+\.(com|org|net)/g) ?? []
    expect(hosts.length).toBeGreaterThan(0)
    for (const host of hosts) expect(host).toMatch(/example\.(com|org|net)$/)
  })

  it('draws a bar for each of 30 days and a total that is their sum', () => {
    const { container } = render(<ProductShowcase />)
    expect(container.querySelectorAll('svg.fill-primary rect')).toHaveLength(30)
    expect(screen.getByText('1,345')).toBeTruthy()
  })

  it('draws the QR code dark on white with its quiet zone', () => {
    const { container } = render(<ProductShowcase />)
    const code = container.querySelector('svg.bg-white')
    expect(code?.getAttribute('viewBox')).toBe('0 0 33 33')
    const path = code?.querySelector('path')?.getAttribute('d') ?? ''
    // The top left finder pattern starts with a run of seven modules.
    expect(path.startsWith('M2 2h7v1h-7z')).toBe(true)
  })
})
