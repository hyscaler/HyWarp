import { Link, useNavigate } from '@tanstack/react-router'
import { CheckCircle2, Loader2, Users } from 'lucide-react'
import { toast } from 'sonner'
import { errorMessage } from '@/api/errors'
import { useSetupInstall, useSetupReview } from '@/hooks/use-setup'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'

const INSTALL_STAGES = [
  'Writing the configuration',
  'Running database migrations',
  'Creating the administrator',
]

/**
 * The last screen when the database had an administrator already: another
 * server of the installation was set up on it first, so this one joined it
 * and created no account (docs/adr/0024-several-instances.md).
 */
export function StepJoined() {
  return (
    <Card>
      <CardHeader>
        <CardTitle className='flex items-center gap-2'>
          <Users aria-hidden='true' className='size-5' />
          Joined an existing installation
        </CardTitle>
        <CardDescription>
          This database was already set up by another server, so this server now
          serves the same installation. No new administrator was created: sign
          in with the administrator account the installation already has.
        </CardDescription>
      </CardHeader>
      <CardFooter className='mt-6 justify-end'>
        <Button asChild>
          <Link to='/sign-in' replace>
            Sign in
          </Link>
        </Button>
      </CardFooter>
    </Card>
  )
}

export function StepReview() {
  const navigate = useNavigate()
  const review = useSetupReview()
  const install = useSetupInstall()

  function onInstall() {
    install.mutate(undefined, {
      onSuccess: (result) => {
        // A server that joined stays on its own screen, which says so.
        if (result.joined) return
        toast.success('Installed. Sign in with the administrator account.')
        navigate({ to: '/sign-in', replace: true })
      },
    })
  }

  const rows: [string, string][] = review.data
    ? [
        ['Public URL', review.data.public_url],
        ['Bind address', `${review.data.bind_host}:${review.data.port}`],
        ['Behind a proxy', review.data.behind_proxy ? 'Yes' : 'No'],
        ['Database', review.data.database],
        ['Administrator', review.data.admin_email],
      ]
    : []

  if (install.data?.joined) return <StepJoined />

  return (
    <Card>
      <CardHeader>
        <CardTitle>Review and install</CardTitle>
        <CardDescription>
          Check the answers. Installing writes the configuration file, runs the
          database migrations and creates the administrator.
        </CardDescription>
      </CardHeader>
      <CardContent className='space-y-4'>
        {review.isPending && (
          <p className='text-sm text-muted-foreground'>
            Loading the answers...
          </p>
        )}
        {review.isError && (
          <Alert variant='destructive'>
            <AlertDescription>{errorMessage(review.error)}</AlertDescription>
          </Alert>
        )}
        {rows.length > 0 && (
          <dl className='divide-y rounded-md border text-sm'>
            {rows.map(([label, value]) => (
              <div
                key={label}
                className='grid gap-1 p-3 sm:grid-cols-[10rem_1fr]'
              >
                <dt className='text-muted-foreground'>{label}</dt>
                <dd className='font-mono break-all'>{value}</dd>
              </div>
            ))}
          </dl>
        )}
        {install.isPending && (
          <Alert>
            <Loader2 className='animate-spin' />
            <AlertTitle>Installing</AlertTitle>
            <AlertDescription>
              <ul className='list-inside list-disc'>
                {INSTALL_STAGES.map((stage) => (
                  <li key={stage}>{stage}</li>
                ))}
              </ul>
            </AlertDescription>
          </Alert>
        )}
        {install.isSuccess && (
          <Alert>
            <CheckCircle2 />
            <AlertTitle>Installed</AlertTitle>
          </Alert>
        )}
        {install.isError && (
          <Alert variant='destructive'>
            <AlertTitle>The install did not finish</AlertTitle>
            <AlertDescription>{errorMessage(install.error)}</AlertDescription>
          </Alert>
        )}
      </CardContent>
      <CardFooter className='mt-6 justify-between'>
        <Button variant='outline' asChild disabled={install.isPending}>
          <Link to='/installation/step-4'>Back</Link>
        </Button>
        <Button
          onClick={onInstall}
          disabled={!review.isSuccess || install.isPending || install.isSuccess}
        >
          {install.isPending && <Loader2 className='animate-spin' />}
          Install
        </Button>
      </CardFooter>
    </Card>
  )
}
