import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { Link, useNavigate } from '@tanstack/react-router'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { type SetupAdminValues, setupAdminSchema } from '@/lib/validation'
import { useSetupAdmin } from '@/hooks/use-setup'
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
import { PasswordInput } from '@/components/password-input'

const FIELDS = ['name', 'email', 'password'] as const

export function StepAdmin() {
  const navigate = useNavigate()
  const admin = useSetupAdmin()
  const form = useForm<SetupAdminValues>({
    resolver: zodResolver(setupAdminSchema),
    defaultValues: { name: '', email: '', password: '', confirm_password: '' },
  })

  function onSubmit({ name, email, password }: SetupAdminValues) {
    admin.mutate(
      { name, email, password },
      {
        onSuccess: () => navigate({ to: '/installation/step-5' }),
        onError: (error) => {
          if (!applyFieldErrors(error, form.setError, FIELDS)) {
            handleServerError(error)
          }
        },
      }
    )
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Administrator</CardTitle>
        <CardDescription>
          The first account. It can create other users after the install.
        </CardDescription>
      </CardHeader>
      <Form {...form}>
        <form onSubmit={form.handleSubmit(onSubmit)}>
          <CardContent className='space-y-4'>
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
                    <Input type='email' autoComplete='username' {...field} />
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
                  <FormDescription>
                    Between 12 and 256 characters.
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='confirm_password'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Confirm password</FormLabel>
                  <FormControl>
                    <PasswordInput autoComplete='new-password' {...field} />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
          </CardContent>
          <CardFooter className='mt-6 justify-between'>
            <Button variant='outline' asChild>
              <Link to='/installation/step-3'>Back</Link>
            </Button>
            <Button type='submit' disabled={admin.isPending}>
              Continue
            </Button>
          </CardFooter>
        </form>
      </Form>
    </Card>
  )
}
