import {
  LayoutDashboard,
  Palette,
  Settings,
  ShieldCheck,
  UserCog,
  Users,
} from 'lucide-react'
import { auditNavItem } from '@/features/audit/nav'
import { blockedHostsNavItem } from '@/features/blocked-hosts/nav'
import { linksNavItem } from '@/features/links/nav'
import { organizationNavItem } from '@/features/organizations/nav'
import { takedownsNavItem } from '@/features/takedowns/nav'
import { tokensNavItem } from '@/features/tokens/nav'
import { type NavGroup } from './types'

export const navGroups: NavGroup[] = [
  {
    title: 'Workspace',
    items: [
      { title: 'Dashboard', url: '/dashboard', icon: LayoutDashboard },
      linksNavItem,
      organizationNavItem,
    ],
  },
  {
    title: 'Site admin',
    items: [
      { title: 'Users', url: '/users', icon: Users, adminOnly: true },
      auditNavItem,
      blockedHostsNavItem,
      takedownsNavItem,
      tokensNavItem,
    ],
  },
  {
    title: 'Account',
    items: [
      {
        title: 'Settings',
        icon: Settings,
        items: [
          { title: 'Profile', url: '/settings', icon: UserCog },
          { title: 'Security', url: '/settings/account', icon: ShieldCheck },
          { title: 'Appearance', url: '/settings/appearance', icon: Palette },
        ],
      },
    ],
  },
]

/** The navigation a user may see: admin-only entries are dropped for members. */
export function visibleNavGroups(isAdmin: boolean): NavGroup[] {
  return navGroups
    .map((group) => ({
      ...group,
      items: group.items.filter((item) => isAdmin || !item.adminOnly),
    }))
    .filter((group) => group.items.length > 0)
}
