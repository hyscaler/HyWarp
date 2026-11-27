import { Link } from '@tanstack/react-router'
import { APP_NAME, APP_TAGLINE } from '@/config/app'
import { Logo } from '@/assets/logo'
import { isAdmin } from '@/stores/auth-store'
import { HOME_PATH } from '@/lib/paths'
import { useLayout } from '@/context/layout-provider'
import { useCurrentUser } from '@/hooks/use-session'
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
  useSidebar,
} from '@/components/ui/sidebar'
import { visibleNavGroups } from './nav-data'
import { NavGroup } from './nav-group'
import { NavUser } from './nav-user'

function AppBrand() {
  const { setOpenMobile } = useSidebar()
  return (
    <SidebarMenu>
      <SidebarMenuItem>
        <SidebarMenuButton size='lg' asChild>
          <Link to={HOME_PATH} onClick={() => setOpenMobile(false)}>
            <div className='flex aspect-square size-8 items-center justify-center rounded-lg bg-sidebar-primary text-sidebar-primary-foreground'>
              <Logo className='size-4' />
            </div>
            <div className='grid flex-1 text-start text-sm leading-tight'>
              <span className='truncate font-semibold'>{APP_NAME}</span>
              <span className='truncate text-xs'>{APP_TAGLINE}</span>
            </div>
          </Link>
        </SidebarMenuButton>
      </SidebarMenuItem>
    </SidebarMenu>
  )
}

export function AppSidebar() {
  const { collapsible, variant } = useLayout()
  const user = useCurrentUser()
  return (
    <Sidebar collapsible={collapsible} variant={variant}>
      <SidebarHeader>
        <AppBrand />
      </SidebarHeader>
      <SidebarContent>
        {visibleNavGroups(isAdmin(user)).map((props) => (
          <NavGroup key={props.title} {...props} />
        ))}
      </SidebarContent>
      <SidebarFooter>{user && <NavUser user={user} />}</SidebarFooter>
      <SidebarRail />
    </Sidebar>
  )
}
