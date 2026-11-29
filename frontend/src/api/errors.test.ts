import { describe, expect, it } from 'vitest'
import {
  ApiError,
  errorMessage,
  hasStatus,
  isApiError,
  parseProblem,
} from './errors'

describe('ApiError', () => {
  it('keeps the problem fields', () => {
    const error = new ApiError(
      422,
      {
        type: 'https://example.com/invalid',
        title: 'Invalid input',
        detail: 'Check the fields.',
        errors: { port: 'must be between 1 and 65535' },
      },
      undefined
    )
    expect(error).toBeInstanceOf(Error)
    expect(error.name).toBe('ApiError')
    expect(error.status).toBe(422)
    expect(error.title).toBe('Invalid input')
    expect(error.detail).toBe('Check the fields.')
    expect(error.message).toBe('Check the fields.')
    expect(error.type).toBe('https://example.com/invalid')
    expect(error.errors).toEqual({ port: 'must be between 1 and 65535' })
    expect(error.retryAfter).toBeUndefined()
  })

  it('falls back to a title per status class', () => {
    expect(new ApiError(0).title).toBe('Network error')
    expect(new ApiError(503).title).toBe(
      'The server failed to answer. Try again in a moment.'
    )
    expect(new ApiError(404).title).toBe('The request failed. Try again.')
    const error = new ApiError(404)
    expect(error.message).toBe('The request failed. Try again.')
    expect(error.type).toBe('about:blank')
    expect(error.errors).toEqual({})
  })

  it('carries Retry-After seconds', () => {
    expect(new ApiError(429, {}, 30).retryAfter).toBe(30)
  })
})

describe('isApiError and hasStatus', () => {
  it('recognises ApiError only', () => {
    expect(isApiError(new ApiError(401))).toBe(true)
    expect(isApiError(new Error('x'))).toBe(false)
    expect(isApiError('401')).toBe(false)
  })

  it('compares the status', () => {
    expect(hasStatus(new ApiError(401), 401)).toBe(true)
    expect(hasStatus(new ApiError(403), 401)).toBe(false)
    expect(hasStatus(new Error('401'), 401)).toBe(false)
  })
})

describe('parseProblem', () => {
  it('returns nothing for non-objects', () => {
    expect(parseProblem(undefined)).toEqual({})
    expect(parseProblem(null)).toEqual({})
    expect(parseProblem('oops')).toEqual({})
  })

  it('keeps typed fields and drops the rest', () => {
    expect(
      parseProblem({
        type: 'about:blank',
        title: 'Invalid input',
        status: 422,
        detail: 'Bad',
        errors: { email: 'taken' },
        instance: '/x',
      })
    ).toEqual({
      type: 'about:blank',
      title: 'Invalid input',
      status: 422,
      detail: 'Bad',
      errors: { email: 'taken' },
    })
  })

  it('ignores fields of the wrong type', () => {
    expect(
      parseProblem({ type: 1, title: false, status: '422', detail: {} })
    ).toEqual({})
    expect(parseProblem({ errors: ['a'] })).toEqual({})
    expect(parseProblem({ errors: { a: 1 } })).toEqual({})
    expect(parseProblem({ errors: null })).toEqual({})
  })

  it('keeps the rows of an import only when every row is well formed', () => {
    const rows = [
      { row: 2, column: 'slug', message: 'is taken' },
      { row: 3, column: null, message: 'has 2 fields' },
    ]
    expect(parseProblem({ rows })).toEqual({ rows })
    expect(new ApiError(422, { rows }).rows).toEqual(rows)
    expect(new ApiError(422).rows).toEqual([])
    for (const bad of [
      'rows',
      [null],
      [{ row: '2', column: null, message: 'x' }],
      [{ row: 2, column: 1, message: 'x' }],
      [{ row: 2, message: 'x' }],
      [{ row: 2, column: 'slug', message: 1 }],
      [...rows, 'x'],
    ]) {
      expect(parseProblem({ rows: bad })).toEqual({})
    }
  })
})

describe('errorMessage', () => {
  it('prefers detail, then title', () => {
    expect(errorMessage(new ApiError(401, { detail: 'Wrong email' }))).toBe(
      'Wrong email'
    )
    expect(errorMessage(new ApiError(401, { title: 'Unauthorized' }))).toBe(
      'Unauthorized'
    )
  })

  it('adds the wait time to 429 answers', () => {
    expect(
      errorMessage(new ApiError(429, { detail: 'Too many tries.' }, 60))
    ).toBe('Too many tries. Try again in 60 seconds.')
    expect(errorMessage(new ApiError(429, { title: 'Slow down.' }, 5))).toBe(
      'Slow down. Try again in 5 seconds.'
    )
    expect(errorMessage(new ApiError(429, { detail: 'Too many.' }))).toBe(
      'Too many.'
    )
  })

  it('hides anything that is not an ApiError', () => {
    expect(errorMessage(new Error('internal stack'))).toBe(
      'Something went wrong.'
    )
    expect(errorMessage(undefined, 'Fallback')).toBe('Fallback')
  })
})
