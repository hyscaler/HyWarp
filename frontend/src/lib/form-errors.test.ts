import { describe, expect, it, vi } from 'vitest'
import { ApiError } from '@/api/errors'
import { applyFieldErrors } from './form-errors'

type Values = { port: number; public_url: string }

describe('applyFieldErrors', () => {
  it('ignores errors that are not ApiError', () => {
    const setError = vi.fn()
    expect(applyFieldErrors<Values>(new Error('x'), setError, ['port'])).toBe(
      false
    )
    expect(setError).not.toHaveBeenCalled()
  })

  it('copies known fields and skips unknown ones', () => {
    const setError = vi.fn()
    const error = new ApiError(422, {
      errors: { port: 'must be between 1 and 65535', other: 'nope' },
    })
    expect(
      applyFieldErrors<Values>(error, setError, ['port', 'public_url'])
    ).toBe(true)
    expect(setError).toHaveBeenCalledTimes(1)
    expect(setError).toHaveBeenCalledWith('port', {
      type: 'server',
      message: 'must be between 1 and 65535',
    })
  })

  it('renames server keys through the field map', () => {
    const setError = vi.fn()
    const error = new ApiError(422, { errors: { url: 'bad url' } })
    expect(
      applyFieldErrors<Values>(error, setError, ['public_url'], {
        url: 'public_url',
      })
    ).toBe(true)
    expect(setError).toHaveBeenCalledWith('public_url', {
      type: 'server',
      message: 'bad url',
    })
  })

  it('reports false when nothing matched', () => {
    const setError = vi.fn()
    const error = new ApiError(422, { errors: { other: 'x' } })
    expect(applyFieldErrors<Values>(error, setError, ['port'])).toBe(false)
  })
})
