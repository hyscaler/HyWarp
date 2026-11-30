import { Link } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { Building2, Link2, ShieldCheck, UserCog, Users } from 'lucide-react'
import { isAdmin } from '@/stores/auth-store'
import { formatTimestamp } from '@/lib/format'
import { workspaceName } from '@/lib/workspaces'
import { useLinks } from '@/hooks/use-links'
import { useCurrentUser } from '@/hooks/use-session'
import { useWorkspace } from '@/hooks/use-workspace'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'

export function Dashboard() {
  const user = useCurrentUser()
  const { current: workspace } = useWorkspace()
  // One row is enough: only the total is shown.
  const links = useLinks(workspace?.id, '', '', 1, 1)
  const name = workspace ? workspaceName(workspace) : 'your workspace'

  return (
    <>
      <AppHeader />
      <Main>
        <div className='mb-6 space-y-1'>
          <h1 className='text-2xl font-bold tracking-tight'>
            Welcome{user ? `, ${user.name}` : ''}
          </h1>
          <p className='text-muted-foreground'>
            Shorten links, share them, and change where they go at any time with{' '}
            {APP_NAME}.
          </p>
        </div>
        <div className='grid gap-4 sm:grid-cols-2 lg:grid-cols-3'>
          <Card>
            <CardHeader>
              <CardTitle className='flex items-center gap-2'>
                <Link2 className='size-4' /> Links
              </CardTitle>
              <CardDescription>
                Short links in {name}, and where they go.
              </CardDescription>
            </CardHeader>
            <CardContent className='space-y-3'>
              <p className='text-sm'>
                <span className='text-2xl font-bold tabular-nums'>
                  {links.data ? links.data.total : '...'}
                </span>{' '}
                <span className='text-muted-foreground'>
                  {links.data?.total === 1 ? 'link' : 'links'}
                </span>
              </p>
              <Button size='sm' asChild>
                <Link to='/links'>Open links</Link>
              </Button>
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle className='flex items-center gap-2'>
                <Building2 className='size-4' /> Workspace
              </CardTitle>
              <CardDescription>
                {workspace?.kind === 'organization'
                  ? `You are working in ${name}. Its members share these links.`
                  : 'You are working in Personal. Only you see these links.'}
              </CardDescription>
            </CardHeader>
            <CardContent className='space-y-2 text-sm'>
              {workspace?.kind === 'organization' && (
                <div className='flex items-center justify-between'>
                  <span className='text-muted-foreground'>Your role</span>
                  <Badge variant='secondary' className='capitalize'>
                    {workspace.role}
                  </Badge>
                </div>
              )}
              <Button variant='outline' size='sm' asChild>
                <Link to='/organization'>
                  {workspace?.kind === 'organization'
                    ? 'Organization settings'
                    : 'Create an organization'}
                </Link>
              </Button>
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle className='flex items-center gap-2'>
                <UserCog className='size-4' /> Your account
              </CardTitle>
              <CardDescription className='wrap-anywhere'>
                {user?.email}
              </CardDescription>
            </CardHeader>
            <CardContent className='space-y-2 text-sm'>
              <div className='flex items-center justify-between'>
                <span className='text-muted-foreground'>Role</span>
                <Badge variant='secondary' className='capitalize'>
                  {user?.role}
                </Badge>
              </div>
              <div className='flex items-center justify-between'>
                <span className='text-muted-foreground'>Last sign-in</span>
                <span>{formatTimestamp(user?.last_login_at)}</span>
              </div>
            </CardContent>
          </Card>
          <Card>
            <CardHeader>
              <CardTitle className='flex items-center gap-2'>
                <ShieldCheck className='size-4' /> Security
              </CardTitle>
              <CardDescription>
                Two-factor authentication is {user?.totp_enabled ? 'on' : 'off'}
                .
              </CardDescription>
            </CardHeader>
            <CardContent>
              <Button variant='outline' size='sm' asChild>
                <Link to='/settings/account'>Manage security</Link>
              </Button>
            </CardContent>
          </Card>
          {isAdmin(user) && (
            <Card>
              <CardHeader>
                <CardTitle className='flex items-center gap-2'>
                  <Users className='size-4' /> Users
                </CardTitle>
                <CardDescription>
                  Create accounts and manage roles.
                </CardDescription>
              </CardHeader>
              <CardContent>
                <Button variant='outline' size='sm' asChild>
                  <Link to='/users'>Manage users</Link>
                </Button>
              </CardContent>
            </Card>
          )}
        </div>
      </Main>
    </>
  )
}
