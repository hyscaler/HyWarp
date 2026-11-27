import { useSearch } from '@tanstack/react-router'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { AuthLayout } from '../auth-layout'
import { UserAuthForm } from './components/user-auth-form'
import { ForgotLink } from './forgot-link'
import { SignUpLink } from './sign-up-link'
import { SsoButton } from './sso-button'

const DESCRIPTION = 'Enter your email and password.'

export function SignIn() {
  const { redirect, sso_error } = useSearch({ from: '/(auth)/sign-in' })

  return (
    <AuthLayout>
      <Card className='w-full max-w-sm gap-4'>
        <CardHeader>
          <CardTitle className='text-lg tracking-tight'>Sign in</CardTitle>
          <CardDescription>{DESCRIPTION}</CardDescription>
        </CardHeader>
        <CardContent>
          <UserAuthForm redirectTo={redirect} />
          <SsoButton redirectTo={redirect} error={sso_error} />
          <ForgotLink />
          <SignUpLink />
        </CardContent>
      </Card>
    </AuthLayout>
  )
}
