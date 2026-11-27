import { type z } from 'zod'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { profileSchema } from '@/lib/validation'
import { useUpdateProfile } from '@/hooks/use-me'
import { useCurrentUser } from '@/hooks/use-session'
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
import { Input } from '@/components/ui/input'

type ProfileValues = z.infer<typeof profileSchema>

export function ProfileForm() {
  const user = useCurrentUser()
  const updateProfile = useUpdateProfile()

  const form = useForm<ProfileValues>({
    resolver: zodResolver(profileSchema),
    values: { name: user?.name ?? '' },
  })

  function onSubmit(data: ProfileValues) {
    updateProfile.mutate(data.name, {
      onSuccess: () => toast.success('Profile updated.'),
      onError: (error) => {
        if (!applyFieldErrors(error, form.setError, ['name'])) {
          handleServerError(error)
        }
      },
    })
  }

  return (
    <Form {...form}>
      <form onSubmit={form.handleSubmit(onSubmit)} className='space-y-8'>
        <FormItem>
          <FormLabel>Email</FormLabel>
          <Input value={user?.email ?? ''} disabled readOnly />
          <FormDescription>
            Only an administrator can change the email address.
          </FormDescription>
        </FormItem>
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
        <Button type='submit' disabled={updateProfile.isPending}>
          Update profile
        </Button>
      </form>
    </Form>
  )
}
