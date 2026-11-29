import {
  Ban,
  CircleCheck,
  Clock,
  Pause,
  ShieldAlert,
  type LucideIcon,
} from 'lucide-react'
import type { LinkStatus } from '@/api/types'
import { Badge } from '@/components/ui/badge'

const STATUSES: Record<
  LinkStatus,
  {
    label: string
    variant: 'secondary' | 'outline' | 'destructive'
    icon: LucideIcon
  }
> = {
  active: { label: 'Active', variant: 'secondary', icon: CircleCheck },
  expired: { label: 'Expired', variant: 'outline', icon: Clock },
  disabled: { label: 'Disabled', variant: 'outline', icon: Pause },
  blocked: { label: 'Blocked', variant: 'destructive', icon: ShieldAlert },
  taken_down: { label: 'Taken down', variant: 'destructive', icon: Ban },
}

/** A link's status: the label, with an icon so no two statuses differ by text alone. */
export function StatusBadge({ status }: { status: LinkStatus }) {
  const { label, variant, icon: Icon } = STATUSES[status]
  return (
    <Badge variant={variant}>
      <Icon aria-hidden='true' />
      {label}
    </Badge>
  )
}
