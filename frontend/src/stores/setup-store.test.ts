import { describe, expect, it } from 'vitest'
import { canOpenStep, firstOpenStep, useSetupStore } from './setup-store'

describe('useSetupStore', () => {
  it('records completed steps once and in order', () => {
    const { complete } = useSetupStore.getState()
    complete(3)
    complete(1)
    complete(3)
    expect(useSetupStore.getState().completed).toEqual([1, 3])
    useSetupStore.getState().reset()
    expect(useSetupStore.getState().completed).toEqual([])
  })

  it('keeps the same state object when nothing changes', () => {
    useSetupStore.getState().complete(1)
    const before = useSetupStore.getState()
    before.complete(1)
    expect(useSetupStore.getState()).toBe(before)
  })
})

describe('canOpenStep', () => {
  it('opens step 1 always and later steps after their predecessors', () => {
    expect(canOpenStep([], 1)).toBe(true)
    expect(canOpenStep([], 2)).toBe(false)
    expect(canOpenStep([1], 2)).toBe(true)
    expect(canOpenStep([1, 3], 4)).toBe(false)
    expect(canOpenStep([1, 2, 3, 4], 5)).toBe(true)
  })
})

describe('firstOpenStep', () => {
  it('finds the first step not accepted yet', () => {
    expect(firstOpenStep([])).toBe(1)
    expect(firstOpenStep([1, 2])).toBe(3)
    expect(firstOpenStep([1, 3])).toBe(2)
    expect(firstOpenStep([1, 2, 3, 4, 5])).toBe(5)
  })
})
