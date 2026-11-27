import { act, renderHook } from '@testing-library/react'
import { describe, expect, it } from 'vitest'
import useDialogState from './use-dialog-state'

describe('useDialogState', () => {
  it('toggles a named dialog', () => {
    const { result } = renderHook(() => useDialogState<'edit' | 'delete'>())
    expect(result.current[0]).toBeNull()
    act(() => result.current[1]('edit'))
    expect(result.current[0]).toBe('edit')
    act(() => result.current[1]('delete'))
    expect(result.current[0]).toBe('delete')
    act(() => result.current[1]('delete'))
    expect(result.current[0]).toBeNull()
  })
})
