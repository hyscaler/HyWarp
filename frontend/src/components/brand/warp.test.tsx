import { render } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { WarpCurve, WarpField } from './warp'

describe('WarpCurve', () => {
  it('is decoration: hidden from screen readers and out of the pointer way', () => {
    const { container } = render(<WarpCurve className='w-16' />)
    const svg = container.querySelector('svg')
    expect(svg?.getAttribute('aria-hidden')).toBe('true')
    expect(svg?.classList.contains('pointer-events-none')).toBe(true)
    expect(svg?.classList.contains('w-16')).toBe(true)
  })
})

describe('WarpField', () => {
  it('sits behind its parent, hidden from screen readers, with its lanes', () => {
    const { container } = render(<WarpField className='opacity-50' />)
    const field = container.firstElementChild
    expect(field?.getAttribute('aria-hidden')).toBe('true')
    expect(field?.classList.contains('-z-10')).toBe(true)
    expect(field?.classList.contains('opacity-50')).toBe(true)
    expect(container.querySelectorAll('svg path')).toHaveLength(8)
  })
})
