import { useState } from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { Link, useNavigate, useSearch } from '@tanstack/react-router'
import { Loader2, UserPlus } from 'lucide-react'
import { captchaError } from '@/api/captcha'
import { errorMessage } from '@/api/errors'
import { applyFieldErrors } from '@/lib/form-errors'
import { HOME_PATH, SIGN_IN_PATH } from '@/lib/paths'
import { type SignUpValues, signUpSchema } from '@/lib/validation'
import { useTheme } from '@/context/theme-provider'
import { useCaptcha } from '@/hooks/use-captcha'
import { useSignUp } from '@/hooks/use-sign-up'
import { usePrivacyUrl } from '@/hooks/use-site'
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
import {
  Form,
  FormControl,
  FormDescription,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
import { Captcha } from '@/components/captcha'
import { PasswordInput } from '@/components/password-input'
import { AuthLayout } from '../auth-layout'

export function SignUp() {
  const navigate = useNavigate()
  const { invitation, email: invitedEmail } = useSearch({
    from: '/(auth)/sign-up',
  })
  const signUp = useSignUp()
  const { resolvedTheme } = useTheme()
  const captcha = useCaptcha('always', resolvedTheme)
  const privacy = usePrivacyUrl()
  const [sent, setSent] = useState(false)
  const form = useForm<SignUpValues>({
    resolver: zodResolver(signUpSchema),
    defaultValues: {
      name: '',
      email: invitedEmail ?? '',
      password: '',
      confirm_password: '',
      organization_name: '',
      organization_slug: '',
    },
  })

  function onSubmit(values: SignUpValues) {
    const { name, email, password } = values
    const { ok, ...challenge } = captcha.take()
    if (!ok) return
    signUp.mutate(
      {
        name,
        email,
        password,
        ...challenge,
        ...(invitation
          ? { invitation }
          : {
              ...(values.organization_name && {
                organization_name: values.organization_name,
              }),
              ...(values.organization_slug && {
                organization_slug: values.organization_slug,
              }),
            }),
      },
      {
        onSuccess: (result) => {
          if ('verification_required' in result) {
            captcha.settle()
            setSent(true)
            return
          }
          navigate({ to: HOME_PATH, replace: true })
        },
        onError: (error) => {
          captcha.settle(error)
          applyFieldErrors(error, form.setError, [
            'name',
            'email',
            'password',
            'organization_name',
            'organization_slug',
          ])
        },
      }
    )
  }

  return (
    <AuthLayout>
      <Card className='w-full max-w-sm gap-4'>
        <CardHeader>
          <CardTitle className='text-lg tracking-tight'>
            Create an account
          </CardTitle>
          <CardDescription>
            {invitation
              ? 'You were invited to an organization. Create your account to join it.'
              : 'Your email signs you in. Use a password of at least 12 characters.'}
          </CardDescription>
        </CardHeader>
        <Form {...form}>
          <form onSubmit={form.handleSubmit(onSubmit)}>
            <CardContent className='grid gap-3'>
              {sent && (
                <Alert>
                  <AlertDescription>
                    Check your email: follow the link we sent to finish signing
                    up.
                  </AlertDescription>
                </Alert>
              )}
              {signUp.isError && !captchaError(signUp.error) && (
                <Alert variant='destructive'>
                  <AlertDescription>
                    {errorMessage(signUp.error)}
                  </AlertDescription>
                </Alert>
              )}
              <FormField
                control={form.control}
                name='name'
                render={({ field }) => (
                  <FormItem>
                    <FormLabel>Name</FormLabel>
                    <FormControl>
                      <Input autoComplete='name' {...field} />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
              <FormField
                control={form.control}
                name='email'
                render={({ field }) => (
                  <FormItem>
                    <FormLabel>Email</FormLabel>
                    <FormControl>
                      <Input
                        type='email'
                        autoComplete='username'
                        placeholder='name@example.com'
                        readOnly={Boolean(invitation && invitedEmail)}
                        {...field}
                      />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
              <FormField
                control={form.control}
                name='password'
                render={({ field }) => (
                  <FormItem>
                    <FormLabel>Password</FormLabel>
                    <FormControl>
                      <PasswordInput autoComplete='new-password' {...field} />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
              <FormField
                control={form.control}
                name='confirm_password'
                render={({ field }) => (
                  <FormItem>
                    <FormLabel>Password again</FormLabel>
                    <FormControl>
                      <PasswordInput autoComplete='new-password' {...field} />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
              {!invitation && (
                <>
                  <FormField
                    control={form.control}
                    name='organization_name'
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>Organization name</FormLabel>
                        <FormControl>
                          <Input
                            placeholder='Optional'
                            autoComplete='organization'
                            {...field}
                          />
                        </FormControl>
                        <FormDescription>
                          Fill it in to start an organization you own.
                        </FormDescription>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                  <FormField
                    control={form.control}
                    name='organization_slug'
                    render={({ field }) => (
                      <FormItem>
                        <FormLabel>Organization address</FormLabel>
                        <FormControl>
                          <Input
                            placeholder='Made from the name'
                            autoComplete='off'
                            spellCheck={false}
                            {...field}
                          />
                        </FormControl>
                        <FormMessage />
                      </FormItem>
                    )}
                  />
                </>
              )}
              <Captcha captcha={captcha} />
            </CardContent>
            <CardFooter className='mt-4 flex-col gap-3'>
              <Button className='w-full' disabled={signUp.isPending}>
                {signUp.isPending ? (
                  <Loader2 className='animate-spin' />
                ) : (
                  <UserPlus />
                )}
                Create account
              </Button>
              <p className='text-sm text-muted-foreground'>
                Have an account?{' '}
                <Link to={SIGN_IN_PATH} className='underline'>
                  Sign in
                </Link>
              </p>
              {privacy && (
                <p className='text-sm text-muted-foreground'>
                  <a href={privacy} className='underline'>
                    Privacy
                  </a>
                </p>
              )}
            </CardFooter>
          </form>
        </Form>
      </Card>
    </AuthLayout>
  )
}
