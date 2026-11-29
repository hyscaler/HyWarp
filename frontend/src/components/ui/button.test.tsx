import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { Button } from './button'

describe('Button', () => {
  it('is 36px tall with a mouse and at least 44px on a touch screen', () => {
    render(<Button>Save</Button>)
    const classes = screen.getByRole('button').className.split(' ')
    expect(classes).toContain('h-9')
    expect(classes).toContain('pointer-coarse:min-h-11')
  })

  it('makes an icon button 44px wide on a touch screen, whatever size is passed', () => {
    render(
      <Button size='icon' className='size-8'>
        Menu
      </Button>
    )
    const classes = screen.getByRole('button').className.split(' ')
    expect(classes).toContain('pointer-coarse:min-w-11')
    expect(classes).toContain('pointer-coarse:min-h-11')
  })
})
