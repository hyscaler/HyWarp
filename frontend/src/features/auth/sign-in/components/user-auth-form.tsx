import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useNavigate } from '@tanstack/react-router'
import { Loader2, LogIn } from 'lucide-react'
import { isMfaRequired } from '@/api/auth'
import { captchaError } from '@/api/captcha'
import { errorMessage } from '@/api/errors'
import { safeRedirect } from '@/lib/paths'
import { cn } from '@/lib/utils'
import { type SignInValues, signInSchema } from '@/lib/validation'
import { useTheme } from '@/context/theme-provider'
import { useLogin } from '@/hooks/use-auth'
import { useCaptcha } from '@/hooks/use-captcha'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
import { Captcha } from '@/components/captcha'
import { PasswordInput } from '@/components/password-input'

interface UserAuthFormProps extends React.HTMLAttributes<HTMLFormElement> {
  redirectTo?: string
}

export function UserAuthForm({
  className,
  redirectTo,
  ...props
}: UserAuthFormProps) {
  const navigate = useNavigate()
  const login = useLogin()
  const { resolvedTheme } = useTheme()
  // The server asks for a challenge only after failed sign-ins.
  const captcha = useCaptcha('asked', resolvedTheme)

  const form = useForm<SignInValues>({
    resolver: zodResolver(signInSchema),
    defaultValues: { email: '', password: '' },
  })

  function onSubmit(data: SignInValues) {
    const { ok, ...challenge } = captcha.take()
    if (!ok) return
    login.mutate(
      { ...data, ...challenge },
      {
        onSuccess: (result) => {
          if (isMfaRequired(result)) {
            navigate({ to: '/otp', search: { redirect: redirectTo } })
            return
          }
          navigate({ href: safeRedirect(redirectTo), replace: true })
        },
        onError: (error) => {
          captcha.settle(error)
          // Asked for the challenge, the password may well be right.
          if (!captchaError(error)) form.resetField('password')
        },
      }
    )
  }

  return (
    <Form {...form}>
      <form
        onSubmit={form.handleSubmit(onSubmit)}
        className={cn('grid gap-3', className)}
        {...props}
      >
        {login.isError && !captchaError(login.error) && (
          <Alert variant='destructive'>
            <AlertDescription>{errorMessage(login.error)}</AlertDescription>
          </Alert>
        )}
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
                <PasswordInput autoComplete='current-password' {...field} />
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
        <Captcha captcha={captcha} />
        <Button className='mt-2' disabled={login.isPending}>
          {login.isPending ? <Loader2 className='animate-spin' /> : <LogIn />}
          Sign in
        </Button>
      </form>
    </Form>
  )
}
