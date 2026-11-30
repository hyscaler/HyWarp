import { useState } from 'react'
import { useNavigate } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { ChevronsUpDown, Plus } from 'lucide-react'
import type { Workspace } from '@/api/types'
import { workspaceName } from '@/lib/workspaces'
import { useWorkspace } from '@/hooks/use-workspace'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import {
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  useSidebar,
} from '@/components/ui/sidebar'
import { WorkspaceAvatar } from '@/components/workspace-avatar'
import { OrganizationDialog } from '@/features/organizations/components/organization-dialog'

/** Who sees a workspace, in a word or two under its name. */
function roleLine(workspace: Workspace): string {
  if (workspace.kind === 'personal') return 'Only you'
  return workspace.role.charAt(0).toUpperCase() + workspace.role.slice(1)
}

/**
 * Chooses the workspace the whole dashboard shows: Personal or one of the
 * user's organizations. Creating an organization starts here too.
 */
export function WorkspaceSwitcher() {
  const { isMobile } = useSidebar()
  const navigate = useNavigate()
  const { workspaces, current, select, isError } = useWorkspace()
  const [creating, setCreating] = useState(false)

  function choose(value: string) {
    select(Number(value))
    // Page numbers, searches and tabs belong to the workspace left behind.
    navigate({ to: '.', search: {}, replace: true })
  }

  return (
    <>
      <SidebarMenu>
        <SidebarMenuItem>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <SidebarMenuButton
                size='lg'
                aria-label={
                  current
                    ? `Workspace: ${workspaceName(current)}. Switch workspace`
                    : 'Switch workspace'
                }
                className='data-[state=open]:bg-sidebar-accent data-[state=open]:text-sidebar-accent-foreground'
              >
                <WorkspaceAvatar
                  workspace={
                    current ?? { kind: 'personal', name: '', logo: null }
                  }
                />
                <div className='grid flex-1 text-start text-sm leading-tight'>
                  <span className='truncate font-semibold'>
                    {current ? workspaceName(current) : APP_NAME}
                  </span>
                  <span className='truncate text-xs'>
                    {current
                      ? roleLine(current)
                      : isError
                        ? 'Workspaces could not be loaded'
                        : 'Loading workspaces...'}
                  </span>
                </div>
                <ChevronsUpDown className='ms-auto size-4' aria-hidden='true' />
              </SidebarMenuButton>
            </DropdownMenuTrigger>
            <DropdownMenuContent
              className='w-(--radix-dropdown-menu-trigger-width) min-w-64 rounded-lg'
              side={isMobile ? 'bottom' : 'right'}
              align='start'
              sideOffset={4}
            >
              <DropdownMenuLabel className='text-xs text-muted-foreground'>
                Workspaces
              </DropdownMenuLabel>
              <DropdownMenuRadioGroup
                value={current ? String(current.id) : ''}
                onValueChange={choose}
              >
                {workspaces.map((workspace) => (
                  <DropdownMenuRadioItem
                    key={workspace.id}
                    value={String(workspace.id)}
                    className='gap-2 py-2'
                  >
                    <WorkspaceAvatar workspace={workspace} className='size-6' />
                    <span className='grid min-w-0 flex-1 leading-tight'>
                      <span className='truncate'>
                        {workspaceName(workspace)}
                      </span>
                      <span className='truncate text-xs text-muted-foreground'>
                        {roleLine(workspace)}
                      </span>
                    </span>
                  </DropdownMenuRadioItem>
                ))}
              </DropdownMenuRadioGroup>
              <DropdownMenuSeparator />
              <DropdownMenuItem onSelect={() => setCreating(true)}>
                <Plus aria-hidden='true' />
                Create organization
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </SidebarMenuItem>
      </SidebarMenu>
      {creating && <OrganizationDialog onClose={() => setCreating(false)} />}
    </>
  )
}
