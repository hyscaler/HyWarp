import { Link } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { Link2, ShieldCheck, UserCog, Users } from 'lucide-react'
import { isAdmin } from '@/stores/auth-store'
import { formatTimestamp } from '@/lib/format'
import { useCurrentUser } from '@/hooks/use-session'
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
                Create short links and manage where they go.
              </CardDescription>
            </CardHeader>
            <CardContent>
              <Button size='sm' asChild>
                <Link to='/links'>Open links</Link>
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
