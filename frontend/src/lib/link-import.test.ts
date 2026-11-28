import { describe, expect, it } from 'vitest'
import { ApiError } from '@/api/errors'
import { MAX_IMPORT_BYTES } from '@/api/links'
import { fileProblem, importFailure } from './link-import'

describe('fileProblem', () => {
  it('refuses empty and oversized files before sending them', () => {
    expect(fileProblem({ size: 0 })).toBe('The file is empty.')
    expect(fileProblem({ size: 1 })).toBeNull()
    expect(fileProblem({ size: MAX_IMPORT_BYTES })).toBeNull()
    expect(fileProblem({ size: MAX_IMPORT_BYTES + 1 })).toBe(
      'The file is larger than 1 MiB.'
    )
  })
})

describe('importFailure', () => {
  it('lists the rows of a refused file', () => {
    const rows = [{ row: 3, column: 'slug', message: 'is taken' }]
    expect(
      importFailure(
        new ApiError(422, { detail: 'Nothing was imported.', rows })
      )
    ).toEqual({ message: 'Nothing was imported.', rows })
  })

  it('explains a file the server found too large', () => {
    expect(
      importFailure(new ApiError(413, { detail: 'length limit exceeded' }))
    ).toEqual({ message: 'The file is larger than 1 MiB.', rows: [] })
  })

  it('falls back to the usual message', () => {
    expect(
      importFailure(new ApiError(429, { detail: 'Too many.' }, 60))
    ).toEqual({ message: 'Too many. Try again in 60 seconds.', rows: [] })
    expect(importFailure(new Error('stack'))).toEqual({
      message: 'Something went wrong.',
      rows: [],
    })
  })
})
