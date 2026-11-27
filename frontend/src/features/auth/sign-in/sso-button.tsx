import { KeyRound } from 'lucide-react'
import { ssoApi, ssoErrorMessage } from '@/api/sso'
import { useSsoStatus } from '@/hooks/use-sso'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'

type Props = { redirectTo?: string; error?: string }

/** Single sign-on, when the server has a provider; and why it failed. */
export function SsoButton({ redirectTo, error }: Props) {
  const { data } = useSsoStatus()
  return (
    <div className='mt-4 grid gap-3'>
      {error && (
        <Alert variant='destructive'>
          <AlertDescription>{ssoErrorMessage(error)}</AlertDescription>
        </Alert>
      )}
      {data?.enabled && (
        <Button variant='outline' asChild>
          <a href={ssoApi.startUrl(redirectTo)}>
            <KeyRound /> Sign in with {data.name}
          </a>
        </Button>
      )}
    </div>
  )
}
