import type { Workspace } from '@/api/types'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'

/** Switches between the user's workspaces. */
export function WorkspaceSelect({
  workspaces,
  value,
  onChange,
}: {
  workspaces: Workspace[]
  value: number
  onChange: (id: number) => void
}) {
  return (
    <Select
      value={String(value)}
      onValueChange={(next) => onChange(Number(next))}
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
      </SelectContent>
    </Select>
  )
}
