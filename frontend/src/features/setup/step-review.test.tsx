import { QueryClientProvider } from '@tanstack/react-query'
import {
  jsonResponse,
  makeQueryClient,
  mockFetch,
  renderPage,
} from '@/test/helpers'
import { fireEvent, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { StepReview } from './step-review'

const review = {
  public_url: 'https://links.example.com',
  bind_host: '127.0.0.1',
  port: 8080,
  behind_proxy: true,
  database: 'postgres://hywarp:***@db/hywarp',
  admin_email: 'bob@example.com',
}

function renderReview() {
  const queryClient = makeQueryClient()
  return renderPage(() => (
    <QueryClientProvider client={queryClient}>
      <StepReview />
    </QueryClientProvider>
  ))
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('StepReview', () => {
  it('says so when this server joined an existing installation', async () => {
    mockFetch(
      jsonResponse(review),
      jsonResponse({ public_url: review.public_url, joined: true })
    )
    const { container } = renderReview()
    await screen.findByText('bob@example.com')
    fireEvent.click(screen.getByRole('button', { name: 'Install' }))

    await screen.findByText('Joined an existing installation')
    expect(screen.getByText(/No new administrator was created/)).toBeTruthy()
    const signIn = screen.getByRole('link', { name: 'Sign in' })
    expect(signIn.getAttribute('href')).toBe('/sign-in')
    // The review and its Install button are gone.
    expect(screen.queryByRole('button', { name: 'Install' })).toBeNull()
    expect(container.textContent).not.toMatch(/[–—]|--/)
  })
})
