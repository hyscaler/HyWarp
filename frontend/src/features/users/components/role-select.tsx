import type { Role } from '@/api/types'
import { FormControl } from '@/components/ui/form'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'

export function RoleSelect({
  value,
  onChange,
  disabled,
}: {
  value: Role
  onChange: (role: Role) => void
  disabled?: boolean
}) {
  return (
    <Select
      value={value}
      onValueChange={(next) => onChange(next as Role)}
      disabled={disabled}
    >
      <FormControl>
        <SelectTrigger className='w-full'>
          <SelectValue />
        </SelectTrigger>
      </FormControl>
      <SelectContent>
        <SelectItem value='member'>Member</SelectItem>
        <SelectItem value='admin'>Admin</SelectItem>
      </SelectContent>
    </Select>
  )
}
