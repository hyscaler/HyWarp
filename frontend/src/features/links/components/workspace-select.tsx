import type { Workspace } from '@/api/types'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'

/** The entry that opens the organization dialog instead of picking a workspace. */
const CREATE = 'create-organization'

/** Switches between the user's workspaces, or starts a new organization. */
export function WorkspaceSelect({
  workspaces,
  value,
  onChange,
  onCreate,
}: {
  workspaces: Workspace[]
  value: number
  onChange: (id: number) => void
  onCreate: () => void
}) {
  return (
    <Select
      value={String(value)}
      onValueChange={(next) =>
        next === CREATE ? onCreate() : onChange(Number(next))
      }
    >
      <SelectTrigger className='w-56' aria-label='Workspace'>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {workspaces.map((workspace) => (
          <SelectItem key={workspace.id} value={String(workspace.id)}>
            {workspace.kind === 'personal' ? 'Personal' : workspace.name}
            <span className='ms-1 text-xs text-muted-foreground capitalize'>
              ({workspace.role})
            </span>
          </SelectItem>
        ))}
        <SelectSeparator />
        <SelectItem value={CREATE}>Create organization...</SelectItem>
      </SelectContent>
    </Select>
  )
}
