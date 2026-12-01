import { jsonResponse, mockFetch, renderPage } from '@/test/helpers'
import { screen, waitFor, within } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { Landing } from '.'

async function landing() {
  const { container } = renderPage(Landing)
  await screen.findByRole('heading', { level: 1 })
  return container
}

function hrefs(name: string) {
  return screen
    .getAllByRole('link', { name })
    .map((link) => link.getAttribute('href'))
}

describe('Landing', () => {
  it('has one main heading and the page landmarks', async () => {
    await landing()
    expect(screen.getAllByRole('heading', { level: 1 })).toHaveLength(1)
    expect(screen.getByRole('banner')).toBeTruthy()
    expect(screen.getByRole('main')).toBeTruthy()
    expect(screen.getByRole('contentinfo')).toBeTruthy()
  })

  it('offers an account on this server, sign-in, and hosting it yourself', async () => {
    await landing()
    const signUp = hrefs('Create an account')
    expect(signUp.length).toBeGreaterThanOrEqual(2)
    expect(new Set(signUp)).toEqual(new Set(['/sign-up']))
    expect(new Set(hrefs('Sign in'))).toEqual(new Set(['/sign-in']))
    expect(hrefs('Get it from GitHub')).toEqual([
      'https://github.com/hyscaler/HyWarp',
    ])
    expect(new Set(hrefs('hywarp.com'))).toEqual(
      new Set(['https://hywarp.com'])
    )
  })

  it('links within the page only to sections that exist', async () => {
    const container = await landing()
    const anchors = [...container.querySelectorAll('a[href^="#"]')]
    expect(anchors.length).toBeGreaterThanOrEqual(4)
    for (const anchor of anchors) {
      const id = anchor.getAttribute('href')?.slice(1)
      expect(container.querySelector(`[id="${id}"]`)).toBeTruthy()
    }
  })

  it('says in words what each role may do', async () => {
    await landing()
    const table = screen.getByRole('table', {
      name: 'What each role in an organization may do',
    })
    expect(
      within(table)
        .getAllByRole('columnheader')
        .map((header) => header.textContent)
    ).toEqual(['Owner', 'Admin', 'Member', 'Viewer'])
    const row = within(table).getByRole('row', {
      name: /Change or delete any link/,
    })
    expect(
      within(row)
        .getAllByRole('cell')
        .map((cell) => cell.textContent)
    ).toEqual(['Yes', 'Yes', 'No', 'No'])
    expect(within(table).getAllByText('Yes')).toHaveLength(12)
    expect(within(table).getAllByText('No')).toHaveLength(8)
  })

  it('lets the keyboard reach the example request, which may scroll', async () => {
    await landing()
    const example = screen.getByRole('region', {
      name: 'An example request that creates a link',
    })
    expect(example.getAttribute('tabindex')).toBe('0')
    expect(example.textContent).toContain('Authorization: Bearer')
  })

  it('hides its pictures from screen readers and labels the sample', async () => {
    const container = await landing()
    for (const svg of container.querySelectorAll('svg')) {
      expect(svg.closest('[aria-hidden="true"]')).toBeTruthy()
    }
    expect(
      screen.getByText('An example link, with sample numbers.')
    ).toBeTruthy()
  })

  it('links to the privacy policy when the server has one', async () => {
    mockFetch(jsonResponse({ privacy_url: '/privacy' }))
    await landing()
    const footer = screen.getByRole('contentinfo')
    const link = await within(footer).findByRole('link', { name: 'Privacy' })
    expect(link.getAttribute('href')).toBe('/privacy')
  })

  it('shows no privacy link without a policy', async () => {
    mockFetch(jsonResponse({ privacy_url: null }))
    await landing()
    expect(screen.queryByRole('link', { name: 'Privacy' })).toBeNull()
  })

  it("shows this server's own addresses, not made-up ones", async () => {
    mockFetch(
      jsonResponse({
        public_url: 'https://links.test',
        short_url: 'https://s.test',
        privacy_url: null,
      })
    )
    const container = await landing()
    const example = screen.getByRole('region', {
      name: 'An example request that creates a link',
    })
    await waitFor(() =>
      expect(example.textContent).toContain(
        'curl https://links.test/api/v1/workspaces/1/links'
      )
    )
    expect(container.textContent).toContain('s.test/launch')
    expect(container.textContent).not.toContain('go.example.com')
    // What stands for other people's sites stays made up.
    expect(example.textContent).toContain('https://example.com/notes')
    expect(
      screen.getByText(
        'The workspace number, destination and slug above are examples.'
      )
    ).toBeTruthy()
  })

  it('shows the address of the page while the site is unknown', async () => {
    mockFetch(new Error('offline'))
    const container = await landing()
    const here = window.location.origin
    const example = screen.getByRole('region', {
      name: 'An example request that creates a link',
    })
    expect(example.textContent).toContain(
      `curl ${here}/api/v1/workspaces/1/links`
    )
    expect(container.textContent).toContain(
      `${here.replace(/^https?:\/\//, '')}/launch`
    )
    expect(container.textContent).not.toContain('go.example.com')
  })

  it('uses no long dashes', async () => {
    const container = await landing()
    expect(container.textContent).not.toMatch(/[–—]|--/)
  })
})
