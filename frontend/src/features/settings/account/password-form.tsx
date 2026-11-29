import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import {
  type ChangePasswordValues,
  changePasswordSchema,
} from '@/lib/validation'
import { useChangePassword } from '@/hooks/use-me'
import { Button } from '@/components/ui/button'
import {
  Form,
  FormControl,
  FormDescription,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { PasswordInput } from '@/components/password-input'

const FIELDS = ['current_password', 'new_password', 'confirm_password'] as const

export function PasswordForm() {
  const changePassword = useChangePassword()
  const form = useForm<ChangePasswordValues>({
    resolver: zodResolver(changePasswordSchema),
    defaultValues: {
      current_password: '',
      new_password: '',
      confirm_password: '',
    },
  })

  function onSubmit(data: ChangePasswordValues) {
    changePassword.mutate(data, {
      onSuccess: () => {
        form.reset()
        toast.success('Password changed. Your other sessions were signed out.')
      },
      onError: (error) => {
        if (applyFieldErrors(error, form.setError, FIELDS)) return
        if (hasStatus(error, 422)) {
          form.setError('current_password', {
            type: 'server',
            message: 'The current password is not correct.',
          })
          return
        }
        handleServerError(error)
      },
    })
  }

  return (
    <Form {...form}>
      <form onSubmit={form.handleSubmit(onSubmit)} className='space-y-6'>
        <h3 className='font-medium'>Password</h3>
        <FormField
          control={form.control}
          name='current_password'
          render={({ field }) => (
            <FormItem>
              <FormLabel>Current password</FormLabel>
              <FormControl>
                <PasswordInput autoComplete='current-password' {...field} />
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
        <FormField
          control={form.control}
          name='new_password'
          render={({ field }) => (
            <FormItem>
              <FormLabel>New password</FormLabel>
              <FormControl>
                <PasswordInput autoComplete='new-password' {...field} />
              </FormControl>
              <FormDescription>Between 12 and 256 characters.</FormDescription>
              <FormMessage />
            </FormItem>
          )}
        />
        <FormField
          control={form.control}
          name='confirm_password'
          render={({ field }) => (
            <FormItem>
              <FormLabel>Confirm new password</FormLabel>
              <FormControl>
                <PasswordInput autoComplete='new-password' {...field} />
              </FormControl>
              <FormMessage />
            </FormItem>
          )}
        />
        <Button type='submit' disabled={changePassword.isPending}>
          Change password
        </Button>
      </form>
    </Form>
  )
}
