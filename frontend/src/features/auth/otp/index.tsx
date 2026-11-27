import { Link, useSearch } from '@tanstack/react-router'
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { AuthLayout } from '../auth-layout'
import { OtpForm } from './components/otp-form'

export function Otp() {
  const { redirect } = useSearch({ from: '/(auth)/otp' })

  return (
    <AuthLayout>
      <Card className='w-full max-w-md gap-4'>
        <CardHeader>
          <CardTitle className='text-base tracking-tight'>
            Two-factor authentication
          </CardTitle>
          <CardDescription>
            Enter the 6-digit code from your authenticator app.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <OtpForm redirectTo={redirect} />
        </CardContent>
        <CardFooter>
          <p className='text-sm text-muted-foreground'>
            Lost access to your app?{' '}
            <Link
              to='/sign-in'
              search={{ redirect }}
              className='underline underline-offset-4 hover:text-primary'
            >
              Start over
            </Link>{' '}
            or ask an administrator.
          </p>
        </CardFooter>
      </Card>
    </AuthLayout>
  )
}
