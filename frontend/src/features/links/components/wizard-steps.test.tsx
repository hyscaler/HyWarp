import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { WizardSteps } from './wizard-steps'

describe('WizardSteps', () => {
  it('names every step and marks the current one', () => {
    render(<WizardSteps current={2} />)
    const items = screen.getAllByRole('listitem')
    expect(items.map((item) => item.textContent)).toEqual([
      'Step 1 of 3, done:Destination',
      '2Step 2 of 3:Options',
      '3Step 3 of 3:Review',
    ])
    expect(items.map((item) => item.getAttribute('aria-current'))).toEqual([
      null,
      'step',
      null,
    ])
    expect(screen.getByRole('navigation', { name: 'Progress' })).toBeTruthy()
  })
})
