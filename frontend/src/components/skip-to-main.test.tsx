import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { Main } from './layout/main'
import { SkipToMain } from './skip-to-main'

describe('SkipToMain', () => {
  it('points at the main landmark, which can take focus', () => {
    render(
      <>
        <SkipToMain />
        <Main />
      </>
    )
    const link = screen.getByRole('link', { name: 'Skip to Main' })
    const main = screen.getByRole('main')
    expect(link.getAttribute('href')).toBe(`#${main.id}`)
    main.focus()
    expect(document.activeElement).toBe(main)
  })
})
