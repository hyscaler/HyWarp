import { create } from 'zustand'

export const SETUP_STEPS = [1, 2, 3, 4, 5] as const
export type SetupStep = (typeof SETUP_STEPS)[number]

/**
 * Progress through the installation wizard. The answers themselves live on
 * the server; this only remembers which steps were accepted in this tab so a
 * later step is not opened before an earlier one. A reload starts over.
 */
interface SetupState {
  completed: SetupStep[]
  complete: (step: SetupStep) => void
  reset: () => void
}

export const useSetupStore = create<SetupState>()((set) => ({
  completed: [],
  complete: (step) =>
    set((state) =>
      state.completed.includes(step)
        ? state
        : { completed: [...state.completed, step].sort((a, b) => a - b) }
    ),
  reset: () => set({ completed: [] }),
}))

/** Step N opens once every step before it has been accepted. */
export function canOpenStep(completed: readonly SetupStep[], step: SetupStep) {
  for (let previous = 1; previous < step; previous++) {
    if (!completed.includes(previous as SetupStep)) return false
  }
  return true
}

/** The first step that has not been accepted yet. */
export function firstOpenStep(completed: readonly SetupStep[]): SetupStep {
  return SETUP_STEPS.find((step) => !completed.includes(step)) ?? 5
}
