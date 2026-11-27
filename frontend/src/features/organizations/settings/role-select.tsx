import type { WorkspaceRole } from '@/api/types'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'

/** Picks one of the given roles. */
export function WorkspaceRoleSelect({
  roles,
  value,
  onChange,
  disabled,
  label,
}: {
  roles: readonly WorkspaceRole[]
  value: WorkspaceRole
  onChange: (role: WorkspaceRole) => void
  disabled?: boolean
  label: string
}) {
  return (
    <Select
      value={value}
      onValueChange={(next) => onChange(next as WorkspaceRole)}
      disabled={disabled}
    >
      <SelectTrigger className='w-32 capitalize' aria-label={label}>
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {roles.map((role) => (
          <SelectItem key={role} value={role} className='capitalize'>
            {role}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  )
}
