import { afterEach, describe, expect, it, vi } from 'vitest'
import { useWorkspaceStore, WORKSPACE_STORAGE_KEY } from './workspace-store'

afterEach(() => {
  vi.restoreAllMocks()
  localStorage.clear()
  useWorkspaceStore.getState().reload()
})

describe('useWorkspaceStore', () => {
  it('starts with no choice', () => {
    expect(useWorkspaceStore.getState().choices).toEqual({})
    expect(WORKSPACE_STORAGE_KEY).toBe('hywarp.workspace')
  })

  it('keeps a choice per user, in memory and in the browser', () => {
    useWorkspaceStore.getState().choose(1, 5)
    useWorkspaceStore.getState().choose(2, 7)
    useWorkspaceStore.getState().choose(1, 6)
    expect(useWorkspaceStore.getState().choices).toEqual({ '1': 6, '2': 7 })
    expect(localStorage.getItem(WORKSPACE_STORAGE_KEY)).toBe('{"1":6,"2":7}')
  })

  it('reads the stored choices again', () => {
    localStorage.setItem(WORKSPACE_STORAGE_KEY, '{"3":9,"x":1}')
    useWorkspaceStore.getState().reload()
    expect(useWorkspaceStore.getState().choices).toEqual({ '3': 9 })
  })

  it('works for the page when storage is blocked', () => {
    const blocked = () => {
      throw new DOMException('blocked', 'SecurityError')
    }
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(blocked)
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(blocked)
    useWorkspaceStore.getState().reload()
    expect(useWorkspaceStore.getState().choices).toEqual({})
    useWorkspaceStore.getState().choose(1, 5)
    expect(useWorkspaceStore.getState().choices).toEqual({ '1': 5 })
  })
})
