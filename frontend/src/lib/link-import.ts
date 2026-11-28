import { errorMessage, isApiError, type RowProblem } from '@/api/errors'
import { MAX_IMPORT_BYTES } from '@/api/links'

const TOO_LARGE = 'The file is larger than 1 MiB.'

/** Why a chosen file is not worth sending; `null` when it is. */
export function fileProblem(file: Pick<Blob, 'size'>): string | null {
  if (file.size === 0) return 'The file is empty.'
  if (file.size > MAX_IMPORT_BYTES) return TOO_LARGE
  return null
}

/** What a failed import tells the user: a message, and the rows to fix. */
export function importFailure(error: unknown): {
  message: string
  rows: RowProblem[]
} {
  if (!isApiError(error)) return { message: errorMessage(error), rows: [] }
  if (error.status === 413) return { message: TOO_LARGE, rows: [] }
  return { message: errorMessage(error), rows: error.rows }
}
