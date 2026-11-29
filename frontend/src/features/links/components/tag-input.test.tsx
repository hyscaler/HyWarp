import { useState } from 'react'
import { fireEvent, render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import { TagInput } from './tag-input'

function Field({ labelled = true }) {
  const [tags, setTags] = useState<string[]>([])
  const id = labelled ? 'tags' : undefined
  return (
    <>
      {labelled && <label htmlFor='tags'>Tags</label>}
      <TagInput id={id} value={tags} onChange={setTags} suggestions={[]} />
    </>
  )
}

describe('TagInput', () => {
  it('is named by the field label, or by its own label without one', () => {
    const { unmount } = render(<Field />)
    expect(screen.getByRole('combobox', { name: 'Tags' })).toBeTruthy()
    unmount()
    render(<Field labelled={false} />)
    expect(screen.getByRole('combobox', { name: 'Add a tag' })).toBeTruthy()
  })

  it('adds a tag with Enter and removes it with a named button', () => {
    render(<Field />)
    const input = screen.getByRole('combobox', { name: 'Tags' })
    fireEvent.change(input, { target: { value: 'news' } })
    fireEvent.keyDown(input, { key: 'Enter' })
    const remove = screen.getByRole('button', { name: 'Remove tag news' })
    fireEvent.click(remove)
    expect(screen.queryByRole('button', { name: 'Remove tag news' })).toBeNull()
  })

  it('ties an error to the input and announces it', () => {
    render(<Field />)
    const input = screen.getByRole('combobox', { name: 'Tags' })
    expect(input.getAttribute('aria-invalid')).toBe('false')
    expect(input.getAttribute('aria-describedby')).toBeNull()
    fireEvent.change(input, { target: { value: 'x'.repeat(33) } })
    fireEvent.keyDown(input, { key: 'Enter' })
    const alert = screen.getByRole('alert')
    expect(input.getAttribute('aria-invalid')).toBe('true')
    expect(input.getAttribute('aria-describedby')).toBe(alert.id)
  })
})
