import { render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { Logo } from './logo'

describe('Logo', () => {
  it('is a picture screen readers skip, sized by its class', () => {
    const { container } = render(<Logo className='size-8' />)
    const svg = container.querySelector('svg')
    expect(svg?.getAttribute('aria-hidden')).toBe('true')
    expect(svg?.classList.contains('size-8')).toBe(true)
    expect(svg?.classList.contains('size-6')).toBe(false)
  })

  it('draws the tile and the letter in the brand colours', () => {
    const { container } = render(<Logo />)
    expect(container.querySelector('rect.fill-primary')).toBeTruthy()
    expect(
      container.querySelector('path.stroke-primary-foreground')
    ).toBeTruthy()
    expect(container.querySelector('svg')?.classList.contains('size-6')).toBe(
      true
    )
  })
})
