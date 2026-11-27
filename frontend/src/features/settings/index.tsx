import { Outlet } from '@tanstack/react-router'
import { Palette, ShieldCheck, UserCog } from 'lucide-react'
import { Separator } from '@/components/ui/separator'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { SidebarNav } from './components/sidebar-nav'
import { tokensSettingsItem } from './tokens/nav'

const sidebarNavItems = [
  { title: 'Profile', href: '/settings', icon: <UserCog size={18} /> },
  {
    title: 'Security',
    href: '/settings/account',
    icon: <ShieldCheck size={18} />,
  },
  {
    title: 'Appearance',
    href: '/settings/appearance',
    icon: <Palette size={18} />,
  },
  tokensSettingsItem,
]

export function Settings() {
  return (
    <>
      <AppHeader />

      <Main fixed>
        <div className='space-y-0.5'>
          <h1 className='text-2xl font-bold tracking-tight md:text-3xl'>
            Settings
          </h1>
          <p className='text-muted-foreground'>
            Manage your profile, password, two-factor authentication and theme.
          </p>
        </div>
        <Separator className='my-4 lg:my-6' />
        <div className='flex flex-1 flex-col space-y-2 overflow-hidden md:space-y-2 lg:flex-row lg:space-y-0 lg:space-x-12'>
          <aside className='top-0 lg:sticky lg:w-1/5'>
            <SidebarNav items={sidebarNavItems} />
          </aside>
          <div className='flex w-full overflow-y-hidden p-1'>
            <Outlet />
          </div>
        </div>
      </Main>
    </>
  )
}
