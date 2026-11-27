/** RFC 7807 problem details as the server sends them. */
export interface ProblemDetails {
  type?: string
  title?: string
  status?: number
  detail?: string
  errors?: Record<string, string>
}

export class ApiError extends Error {
  readonly status: number
  readonly title: string
  readonly detail?: string
  readonly type: string
  readonly errors: Record<string, string>
  /** Seconds from the `Retry-After` header, set on 429 answers. */
  readonly retryAfter?: number

  constructor(
    status: number,
    problem: ProblemDetails = {},
    retryAfter?: number
  ) {
    const title = problem.title || defaultTitle(status)
    super(problem.detail || title)
    this.name = 'ApiError'
    this.status = status
    this.title = title
    this.detail = problem.detail
    this.type = problem.type || 'about:blank'
    this.errors = problem.errors ?? {}
    this.retryAfter = retryAfter
  }
}

export function isApiError(error: unknown): error is ApiError {
  return error instanceof ApiError
}

export function hasStatus(error: unknown, status: number): boolean {
  return isApiError(error) && error.status === status
}

function defaultTitle(status: number): string {
  if (status === 0) return 'Network error'
  if (status >= 500) return 'Server error'
  return 'Request failed'
}

function isRecordOfStrings(value: unknown): value is Record<string, string> {
  return (
    typeof value === 'object' &&
    value !== null &&
    !Array.isArray(value) &&
    Object.values(value).every((v) => typeof v === 'string')
  )
}

/** Keeps only the known problem fields with the expected types. */
export function parseProblem(body: unknown): ProblemDetails {
  if (typeof body !== 'object' || body === null) return {}
  const raw = body as Record<string, unknown>
  const problem: ProblemDetails = {}
  if (typeof raw.type === 'string') problem.type = raw.type
  if (typeof raw.title === 'string') problem.title = raw.title
  if (typeof raw.status === 'number') problem.status = raw.status
  if (typeof raw.detail === 'string') problem.detail = raw.detail
  if (isRecordOfStrings(raw.errors)) problem.errors = raw.errors
  return problem
}

/** Text that is safe to show to the user for any thrown value. */
export function errorMessage(
  error: unknown,
  fallback = 'Something went wrong.'
): string {
  if (isApiError(error)) {
    if (error.status === 429 && error.retryAfter !== undefined) {
      const base = error.detail || error.title
      return `${base} Try again in ${error.retryAfter} seconds.`
    }
    return error.detail || error.title
  }
  return fallback
}
