import { useState } from 'react'
import { type z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { Link, useNavigate } from '@tanstack/react-router'
import { Loader2, UserPlus } from 'lucide-react'
import { errorMessage } from '@/api/errors'
import { applyFieldErrors } from '@/lib/form-errors'
import { HOME_PATH, SIGN_IN_PATH } from '@/lib/paths'
import { setupAdminSchema } from '@/lib/validation'
import { useSignUp } from '@/hooks/use-sign-up'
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
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
import { PasswordInput } from '@/components/password-input'
import { AuthLayout } from '../auth-layout'

type Values = z.infer<typeof setupAdminSchema>

export function SignUp() {
  const navigate = useNavigate()
  const signUp = useSignUp()
  const [sent, setSent] = useState(false)
  const form = useForm<Values>({
    resolver: zodResolver(setupAdminSchema),
    defaultValues: { name: '', email: '', password: '', confirm_password: '' },
  })

  function onSubmit({ name, email, password }: Values) {
    signUp.mutate(
      { name, email, password },
      {
        onSuccess: (result) => {
          if ('verification_required' in result) {
            setSent(true)
            return
          }
          navigate({ to: HOME_PATH, replace: true })
        },
        onError: (error) =>
          applyFieldErrors(error, form.setError, ['name', 'email', 'password']),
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
            Your email signs you in. Use a password of at least 12 characters.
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
              {signUp.isError && (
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
            </CardFooter>
          </form>
        </Form>
      </Card>
    </AuthLayout>
  )
}
