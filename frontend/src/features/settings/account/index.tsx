import { ShieldAlert } from 'lucide-react'
import { useSession } from '@/hooks/use-session'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Separator } from '@/components/ui/separator'
import { ContentSection } from '../components/content-section'
import { PasswordForm } from './password-form'
import { TotpSection } from './totp-section'

export function SettingsAccount() {
  const required = useSession().data?.totp_required === true
  return (
    <ContentSection
      title='Security'
      desc='Change your password and manage two-factor authentication.'
    >
      <div className='space-y-8'>
        {required && (
          <Alert>
            <ShieldAlert />
            <AlertTitle>Turn on two-factor sign-in to continue</AlertTitle>
            <AlertDescription>
              Your account needs it. Set it up below; the rest of the
              application opens once it is on.
            </AlertDescription>
          </Alert>
        )}
        <PasswordForm />
        <Separator />
        <TotpSection />
      </div>
    </ContentSection>
  )
}
