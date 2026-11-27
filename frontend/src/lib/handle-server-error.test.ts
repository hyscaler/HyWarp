import { toast } from 'sonner'
import { describe, expect, it, vi } from 'vitest'
import { ApiError } from '@/api/errors'
import { handleServerError } from './handle-server-error'

vi.mock('sonner', () => ({ toast: { error: vi.fn() } }))

describe('handleServerError', () => {
  it('toasts the safe message', () => {
    handleServerError(new ApiError(409, { detail: 'Email taken.' }))
    expect(toast.error).toHaveBeenCalledWith('Email taken.')
    handleServerError(new Error('secret internals'))
    expect(toast.error).toHaveBeenLastCalledWith('Something went wrong.')
  })
})
