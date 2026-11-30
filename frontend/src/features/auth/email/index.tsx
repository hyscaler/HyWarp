import { useEffect, useState } from 'react'
import { Link } from '@tanstack/react-router'
import { CheckCircle2, Loader2, MailCheck } from 'lucide-react'
import { captchaError } from '@/api/captcha'
import { errorMessage } from '@/api/errors'
import { SIGN_IN_PATH } from '@/lib/paths'
import { useTheme } from '@/context/theme-provider'
import { useCaptcha } from '@/hooks/use-captcha'
import {
  useForgotPassword,
  useResetPassword,
  useVerifyEmail,
} from '@/hooks/use-email'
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
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Captcha } from '@/components/captcha'
import { PasswordInput } from '@/components/password-input'
import { AuthLayout } from '../auth-layout'

function SignInLink() {
  return (
    <Link to={SIGN_IN_PATH} className='text-sm underline'>
      Back to sign in
    </Link>
  )
}

/** Asks for a reset link; says the same whether or not the email has an account. */
export function ForgotPassword() {
  const forgot = useForgotPassword()
  const { resolvedTheme } = useTheme()
  const captcha = useCaptcha('always', resolvedTheme)
  const [email, setEmail] = useState('')
  return (
    <AuthLayout>
      <Card className='w-full max-w-sm gap-4'>
        <CardHeader>
          <CardTitle className='text-lg tracking-tight'>
            Forgot your password?
          </CardTitle>
          <CardDescription>
            Enter your email and we will send a link to choose a new one.
          </CardDescription>
        </CardHeader>
        <CardContent className='grid gap-3'>
          {forgot.isSuccess ? (
            <Alert>
              <MailCheck />
              <AlertDescription>
                If {email} has an account, a link is on its way. It works for an
                hour.
              </AlertDescription>
            </Alert>
          ) : (
            <form
              className='grid gap-3'
              onSubmit={(e) => {
                e.preventDefault()
                const { ok, ...challenge } = captcha.take()
                if (!ok) return
                forgot.mutate(
                  { email, ...challenge },
                  { onError: (error) => captcha.settle(error) }
                )
              }}
            >
              {forgot.isError && !captchaError(forgot.error) && (
                <Alert variant='destructive'>
                  <AlertDescription>
                    {errorMessage(forgot.error)}
                  </AlertDescription>
                </Alert>
              )}
              <Label htmlFor='email'>Email</Label>
              <Input
                id='email'
                type='email'
                autoComplete='username'
                required
                value={email}
                onChange={(e) => setEmail(e.target.value)}
              />
              <Captcha captcha={captcha} />
              <Button disabled={forgot.isPending}>
                {forgot.isPending && <Loader2 className='animate-spin' />}
                Send the link
              </Button>
            </form>
          )}
        </CardContent>
        <CardFooter>
          <SignInLink />
        </CardFooter>
      </Card>
    </AuthLayout>
  )
}

/** Chooses a new password from a reset link. */
export function ResetPassword({ token }: { token: string }) {
  const reset = useResetPassword()
  const [password, setPassword] = useState('')
  const [again, setAgain] = useState('')
  const differ = again.length > 0 && password !== again
  return (
    <AuthLayout>
      <Card className='w-full max-w-sm gap-4'>
        <CardHeader>
          <CardTitle className='text-lg tracking-tight'>
            Choose a new password
          </CardTitle>
          <CardDescription>
            At least 12 characters. Every device signed in to your account is
            signed out.
          </CardDescription>
        </CardHeader>
        <CardContent className='grid gap-3'>
          {reset.isSuccess ? (
            <Alert>
              <CheckCircle2 />
              <AlertDescription>
                Your password is changed. Sign in with it now.
              </AlertDescription>
            </Alert>
          ) : (
            <form
              className='grid gap-3'
              onSubmit={(e) => {
                e.preventDefault()
                if (!differ) reset.mutate({ token, password })
              }}
            >
              {reset.isError && (
                <Alert variant='destructive'>
                  <AlertDescription>
                    {errorMessage(reset.error)}
                  </AlertDescription>
                </Alert>
              )}
              <Label htmlFor='password'>New password</Label>
              <PasswordInput
                id='password'
                autoComplete='new-password'
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />
              <Label htmlFor='again'>New password again</Label>
              <PasswordInput
                id='again'
                autoComplete='new-password'
                value={again}
                onChange={(e) => setAgain(e.target.value)}
              />
              {differ && (
                <p className='text-sm text-destructive'>
                  The passwords do not match.
                </p>
              )}
              <Button disabled={reset.isPending || differ}>
                {reset.isPending && <Loader2 className='animate-spin' />}
                Change password
              </Button>
            </form>
          )}
        </CardContent>
        <CardFooter>
          <SignInLink />
        </CardFooter>
      </Card>
    </AuthLayout>
  )
}

/** Confirms an email from its link, once, as the page opens. */
export function VerifyEmail({ token }: { token: string }) {
  const verify = useVerifyEmail()
  const { mutate } = verify
  useEffect(() => {
    mutate(token)
  }, [mutate, token])
  return (
    <AuthLayout>
      <Card className='w-full max-w-sm gap-4'>
        <CardHeader>
          <CardTitle className='text-lg tracking-tight'>
            Confirm your email
          </CardTitle>
        </CardHeader>
        <CardContent>
          {verify.isPending && <p className='text-sm'>Confirming...</p>}
          {verify.isSuccess && (
            <Alert>
              <CheckCircle2 />
              <AlertDescription>
                Your email is confirmed. You can sign in now.
              </AlertDescription>
            </Alert>
          )}
          {verify.isError && (
            <Alert variant='destructive'>
              <AlertDescription>{errorMessage(verify.error)}</AlertDescription>
            </Alert>
          )}
        </CardContent>
        <CardFooter>
          <SignInLink />
        </CardFooter>
      </Card>
    </AuthLayout>
  )
}
