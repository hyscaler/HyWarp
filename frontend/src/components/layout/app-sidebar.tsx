import { ScrollText } from 'lucide-react'
import { isAdmin } from '@/stores/auth-store'
import { useLayout } from '@/context/layout-provider'
import { useCurrentUser } from '@/hooks/use-session'
import { usePrivacyUrl } from '@/hooks/use-site'
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
} from '@/components/ui/sidebar'
import { visibleNavGroups } from './nav-data'
import { NavGroup } from './nav-group'
import { NavUser } from './nav-user'
import { WorkspaceSwitcher } from './workspace-switcher'

export function AppSidebar() {
  const { collapsible, variant } = useLayout()
  const user = useCurrentUser()
  const privacy = usePrivacyUrl()
  return (
    <Sidebar collapsible={collapsible} variant={variant}>
      <SidebarHeader>
        <WorkspaceSwitcher />
      </SidebarHeader>
      <SidebarContent>
        {visibleNavGroups(isAdmin(user)).map((props) => (
          <NavGroup key={props.title} {...props} />
        ))}
      </SidebarContent>
      <SidebarFooter>
        {privacy && (
          <SidebarMenu>
            <SidebarMenuItem>
              <SidebarMenuButton asChild size='sm' tooltip='Privacy'>
                <a href={privacy}>
                  <ScrollText />
                  <span>Privacy</span>
                </a>
              </SidebarMenuButton>
            </SidebarMenuItem>
          </SidebarMenu>
        )}
        {user && <NavUser user={user} />}
      </SidebarFooter>
      <SidebarRail />
    </Sidebar>
  )
}
