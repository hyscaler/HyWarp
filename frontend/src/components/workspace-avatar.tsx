import { useState } from 'react'
import { Logo } from '@/assets/logo'
import type { Workspace } from '@/api/types'
import { cn } from '@/lib/utils'
import { workspaceInitials } from '@/lib/workspaces'

/**
 * What stands for a workspace: an organization's logo, or its initials when
 * it has none or the image cannot be loaded. The personal workspace shows
 * the product's mark. Always beside the workspace's name, so it is hidden
 * from screen readers.
 */
export function WorkspaceAvatar({
  workspace,
  className,
}: {
  workspace: Pick<Workspace, 'kind' | 'name' | 'logo'>
  className?: string
}) {
  // The address of the logo that failed, so a new logo is tried again.
  const [failed, setFailed] = useState<string | null>(null)
  if (workspace.kind === 'personal') {
    return <Logo className={cn('size-8', className)} />
  }
  if (workspace.logo && workspace.logo !== failed) {
    const src = workspace.logo
    return (
      <img
        src={src}
        alt=''
        width={32}
        height={32}
        className={cn(
          'size-8 shrink-0 rounded-lg border bg-background object-contain',
          className
        )}
        onError={() => setFailed(src)}
      />
    )
  }
  return (
    <span
      aria-hidden='true'
      className={cn(
        'flex size-8 shrink-0 items-center justify-center rounded-lg bg-sidebar-primary text-xs font-semibold text-sidebar-primary-foreground',
        className
      )}
    >
      {workspaceInitials(workspace.name)}
    </span>
  )
}
