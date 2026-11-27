import type { FieldValues, Path, UseFormSetError } from 'react-hook-form'
import { isApiError } from '@/api/errors'

/**
 * Copies the per-field messages of a 422 problem onto the form. `fieldMap`
 * renames server keys to form fields. Returns whether any field got a message,
 * so the caller can fall back to a toast.
 */
export function applyFieldErrors<T extends FieldValues>(
  error: unknown,
  setError: UseFormSetError<T>,
  fields: readonly Path<T>[],
  fieldMap: Partial<Record<string, Path<T>>> = {}
): boolean {
  if (!isApiError(error)) return false
  let applied = false
  for (const [key, message] of Object.entries(error.errors)) {
    const field = fieldMap[key] ?? (key as Path<T>)
    if (fields.includes(field)) {
      setError(field, { type: 'server', message })
      applied = true
    }
  }
  return applied
}
