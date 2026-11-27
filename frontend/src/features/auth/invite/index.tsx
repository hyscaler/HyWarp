import { Link, useNavigate } from '@tanstack/react-router'
import { Loader2 } from 'lucide-react'
import { errorMessage } from '@/api/errors'
import {
  useAcceptInvitation,
  useInvitationLookup,
} from '@/hooks/use-organizations'
import { useSession } from '@/hooks/use-session'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { AuthLayout } from '../auth-layout'

/** Shows what an invitation link is for, and lets its owner accept it. */
export function AcceptInvitation({ token }: { token: string }) {
  const navigate = useNavigate()
  const lookup = useInvitationLookup(token)
  const session = useSession()
  const accept = useAcceptInvitation()
  const invitation = lookup.data
  const signedIn = session.data !== undefined

  function onAccept() {
    accept.mutate(token, {
      onSuccess: (workspace) =>
        navigate({ to: '/links', search: { workspace: workspace.id } }),
    })
  }

  return (
    <AuthLayout>
      <Card className='w-full max-w-sm gap-4'>
        <CardHeader>
          <CardTitle className='text-lg tracking-tight'>Invitation</CardTitle>
          {invitation && (
            <CardDescription>
              Join <strong>{invitation.organization.name}</strong> as{' '}
              <span className='capitalize'>{invitation.role}</span>. The
              invitation is for {invitation.email}.
            </CardDescription>
          )}
        </CardHeader>
        <CardContent className='grid gap-3'>
          {(lookup.isPending || session.isPending) && (
            <p className='text-sm'>Checking the invitation...</p>
          )}
          {lookup.isError && (
            <Alert variant='destructive'>
              <AlertDescription>{errorMessage(lookup.error)}</AlertDescription>
            </Alert>
          )}
          {accept.isError && (
            <Alert variant='destructive'>
              <AlertDescription>{errorMessage(accept.error)}</AlertDescription>
            </Alert>
          )}
          {invitation && signedIn && (
            <Button onClick={onAccept} disabled={accept.isPending}>
              {accept.isPending && <Loader2 className='animate-spin' />}
              Accept the invitation
            </Button>
          )}
          {invitation && !session.isPending && !signedIn && (
            <>
              <p className='text-sm text-muted-foreground'>
                {invitation.registered
                  ? 'Sign in with that email to accept it.'
                  : 'Create an account with that email to accept it.'}
              </p>
              {invitation.registered ? (
                <Button asChild>
                  <Link
                    to='/sign-in'
                    search={{
                      redirect: `/invite?token=${encodeURIComponent(token)}`,
                    }}
                  >
                    Sign in
                  </Link>
                </Button>
              ) : (
                <Button asChild>
                  <Link
                    to='/sign-up'
                    search={{ invitation: token, email: invitation.email }}
                  >
                    Create an account
                  </Link>
                </Button>
              )}
            </>
          )}
        </CardContent>
        <CardFooter>
          <Link to='/sign-in' className='text-sm underline'>
            Back to sign in
          </Link>
        </CardFooter>
      </Card>
    </AuthLayout>
  )
}
