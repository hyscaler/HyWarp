import { jsonResponse, mockFetch, renderPage } from '@/test/helpers'
import { screen, waitFor, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { AuthLayout } from './auth-layout'

async function layout() {
  const { container } = renderPage(() => (
    <AuthLayout>
      <form aria-label='Sign in'>
        <button>Continue</button>
      </form>
    </AuthLayout>
  ))
  await screen.findByRole('heading', { level: 1 })
  return container
}

describe('AuthLayout', () => {
  it('puts the form in the main landmark', async () => {
    await layout()
    const main = screen.getByRole('main')
    expect(within(main).getByRole('form', { name: 'Sign in' })).toBeTruthy()
    expect(within(main).getByRole('button', { name: 'Continue' })).toBeTruthy()
  })

  it('names the product once, as a link to the home page', async () => {
    await layout()
    const headings = screen.getAllByRole('heading', { level: 1 })
    expect(headings).toHaveLength(1)
    const home = within(headings[0]).getByRole('link', { name: 'HyWarp' })
    expect(home.getAttribute('href')).toBe('/')
  })

  it('reaches the home link, then the theme switch, then the form', async () => {
    const container = await layout()
    const order = [...container.querySelectorAll('a, button')].map(
      (control) => control.textContent
    )
    expect(order).toEqual(['HyWarp', 'Toggle theme', 'Continue'])
  })

  it('hides its pictures from screen readers', async () => {
    const container = await layout()
    const pictures = [...container.querySelectorAll('svg')].filter(
      (svg) => !svg.closest('button')
    )
    expect(pictures.length).toBeGreaterThan(0)
    for (const svg of pictures) {
      expect(svg.closest('[aria-hidden="true"]')).toBeTruthy()
    }
  })

  it('shows the short-link host of this server in the picture', async () => {
    mockFetch(
      jsonResponse({
        public_url: 'https://links.test',
        short_url: 'https://s.test',
        privacy_url: null,
      })
    )
    const container = await layout()
    await waitFor(() =>
      expect(container.textContent).toContain('s.test/launch')
    )
    expect(container.textContent).not.toContain('go.example.com')
  })

  it('shows the address of the page while the site is unknown', async () => {
    mockFetch(new Error('offline'))
    const container = await layout()
    expect(container.textContent).toContain(`${window.location.host}/launch`)
    expect(container.textContent).not.toContain('go.example.com')
  })

  it('uses no long dashes', async () => {
    const container = await layout()
    expect(container.textContent).not.toMatch(/[–—]|--/)
  })
})
