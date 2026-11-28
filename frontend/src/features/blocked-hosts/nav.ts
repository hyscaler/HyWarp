import { ShieldBan } from 'lucide-react'
import { type NavItem } from '@/components/layout/types'

export const blockedHostsNavItem: NavItem = {
  title: 'Blocked hosts',
  url: '/admin/blocked-hosts',
  icon: ShieldBan,
  adminOnly: true,
}
