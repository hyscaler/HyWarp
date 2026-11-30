import type { Workspace } from '@/api/types'

// The workspace the dashboard shows is chosen in the sidebar and kept per
// user in this browser (docs/adr/0023-organization-switcher-and-settings.md).
// The server checks membership on every request; a stored choice only says
// which of the user's own workspaces to show first.

/** Which workspace each user of this browser chose last, by user ID. */
export type WorkspaceChoices = Record<string, number>

/** The stored choices; anything that is not a map of IDs counts as none. */
export function parseChoices(text: string | null): WorkspaceChoices {
  if (text === null) return {}
  let parsed: unknown
  try {
    parsed = JSON.parse(text)
  } catch {
    return {}
  }
  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
    return {}
  }
  const choices: WorkspaceChoices = {}
  for (const [user, id] of Object.entries(parsed)) {
    if (/^[1-9]\d*$/.test(user) && Number.isSafeInteger(id) && id > 0) {
      choices[user] = id as number
    }
  }
  return choices
}

/**
 * The chosen workspace when the user still belongs to it, else their
 * personal one, which the list starts with; null while there is no list.
 */
export function pickWorkspace(
  workspaces: readonly Workspace[],
  chosen: number | undefined
): Workspace | null {
  return workspaces.find((w) => w.id === chosen) ?? workspaces[0] ?? null
}

/** What a workspace is called in the dashboard. */
export function workspaceName(workspace: Workspace): string {
  return workspace.kind === 'personal' ? 'Personal' : workspace.name
}

/** One or two letters to stand for a workspace without a logo. */
export function workspaceInitials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean)
  const letters =
    words.length > 1
      ? [words[0], words[1]].map((word) => [...word][0])
      : [...(words[0] ?? '')].slice(0, 2)
  return letters.join('').toUpperCase()
}
