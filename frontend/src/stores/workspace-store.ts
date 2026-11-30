import { APP_ID } from '@/config/app'
import { create } from 'zustand'
import { parseChoices, type WorkspaceChoices } from '@/lib/workspaces'

/** Where the choices are kept in this browser. */
export const WORKSPACE_STORAGE_KEY = `${APP_ID}.workspace`

function load(): WorkspaceChoices {
  try {
    return parseChoices(localStorage.getItem(WORKSPACE_STORAGE_KEY))
  } catch {
    // Storage is blocked: the choice lasts until the page is reloaded.
    return {}
  }
}

function save(choices: WorkspaceChoices) {
  try {
    localStorage.setItem(WORKSPACE_STORAGE_KEY, JSON.stringify(choices))
  } catch {
    // As above.
  }
}

/**
 * The workspace each user chose in the sidebar, remembered across reloads
 * and sign-ins in this browser. It holds IDs only; what a user may see is
 * decided by the server.
 */
interface WorkspaceState {
  choices: WorkspaceChoices
  choose: (userId: number, workspaceId: number) => void
  /** Reads the stored choices again, as a fresh page load does. */
  reload: () => void
}

export const useWorkspaceStore = create<WorkspaceState>()((set, get) => ({
  choices: load(),
  choose: (userId, workspaceId) => {
    const choices = { ...get().choices, [String(userId)]: workspaceId }
    save(choices)
    set({ choices })
  },
  reload: () => set({ choices: load() }),
}))
