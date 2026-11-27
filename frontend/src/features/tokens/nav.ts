import { KeyRound } from 'lucide-react'
import { type NavItem } from '@/components/layout/types'

export const tokensNavItem: NavItem = {
  title: 'API tokens',
  url: '/tokens',
  icon: KeyRound,
  adminOnly: true,
}
