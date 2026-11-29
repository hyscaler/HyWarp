import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import type { LinkStatus } from '@/api/types'
import { StatusBadge } from './status-badge'

const LABELS: Record<LinkStatus, string> = {
  active: 'Active',
  expired: 'Expired',
  disabled: 'Disabled',
  blocked: 'Blocked',
  taken_down: 'Taken down',
}

function iconOf(status: LinkStatus) {
  const { container, unmount } = render(<StatusBadge status={status} />)
  const svg = container.querySelector('svg')
  expect(svg?.getAttribute('aria-hidden')).toBe('true')
  const markup = svg?.innerHTML
  unmount()
  return markup
}

describe('StatusBadge', () => {
  it.each(Object.entries(LABELS))(
    'shows %s as visible text',
    (status, label) => {
      render(<StatusBadge status={status as LinkStatus} />)
      expect(screen.getByText(label)).toBeTruthy()
    }
  )

  it('gives every status its own hidden icon', () => {
    const icons = (Object.keys(LABELS) as LinkStatus[]).map(iconOf)
    expect(new Set(icons).size).toBe(icons.length)
  })
})
