import { Ban } from 'lucide-react'
import { type NavItem } from '@/components/layout/types'

export const takedownsNavItem: NavItem = {
  title: 'Takedowns',
  url: '/admin/takedowns',
  icon: Ban,
  adminOnly: true,
}
