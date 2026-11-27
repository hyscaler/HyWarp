import { ScrollText } from 'lucide-react'
import { type NavItem } from '@/components/layout/types'

export const auditNavItem: NavItem = {
  title: 'Audit log',
  url: '/audit',
  icon: ScrollText,
  adminOnly: true,
}
