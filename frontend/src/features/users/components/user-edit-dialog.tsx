import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import type { User } from '@/api/types'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { type EditUserValues, editUserSchema } from '@/lib/validation'
import { useCurrentUser } from '@/hooks/use-session'
import { useUpdateUser } from '@/hooks/use-users'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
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
import { Switch } from '@/components/ui/switch'
import { RoleSelect } from './role-select'

const FIELDS = ['name', 'role', 'disabled'] as const

export function UserEditDialog({
  user,
  onClose,
}: {
  user: User
  onClose: () => void
}) {
  const me = useCurrentUser()
  const isSelf = me?.id === user.id
  const updateUser = useUpdateUser()
  const form = useForm<EditUserValues>({
    resolver: zodResolver(editUserSchema),
    defaultValues: {
      name: user.name,
      role: user.role,
      disabled: user.disabled,
    },
  })

  function onSubmit(data: EditUserValues) {
    const { dirtyFields } = form.formState
    const input = {
      ...(dirtyFields.name && { name: data.name }),
      ...(dirtyFields.role && { role: data.role }),
      ...(dirtyFields.disabled && { disabled: data.disabled }),
    }
    if (Object.keys(input).length === 0) {
      onClose()
      return
    }
    updateUser.mutate(
      { id: user.id, input },
      {
        onSuccess: () => {
          toast.success('User updated.')
          onClose()
        },
        onError: (error) => {
          if (!applyFieldErrors(error, form.setError, FIELDS)) {
            handleServerError(error)
          }
        },
      }
    )
  }

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent className='sm:max-w-md'>
        <DialogHeader className='text-start'>
          <DialogTitle>Edit user</DialogTitle>
          <DialogDescription>{user.email}</DialogDescription>
        </DialogHeader>
        <Form {...form}>
          <form
            id='user-edit-form'
            onSubmit={form.handleSubmit(onSubmit)}
            className='space-y-4'
          >
            <FormField
              control={form.control}
              name='name'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Name</FormLabel>
                  <FormControl>
                    <Input autoComplete='off' {...field} />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='role'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Role</FormLabel>
                  <RoleSelect
                    value={field.value}
                    onChange={field.onChange}
                    disabled={isSelf}
                  />
                  {isSelf && (
                    <FormDescription>
                      You cannot change your own role.
                    </FormDescription>
                  )}
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='disabled'
              render={({ field }) => (
                <FormItem className='flex flex-row items-center justify-between rounded-lg border p-3'>
                  <div className='space-y-0.5'>
                    <FormLabel>Disabled</FormLabel>
                    <FormDescription>
                      A disabled user cannot sign in and is signed out now.
                    </FormDescription>
                  </div>
                  <FormControl>
                    <Switch
                      checked={field.value}
                      onCheckedChange={field.onChange}
                      disabled={isSelf}
                    />
                  </FormControl>
                </FormItem>
              )}
            />
          </form>
        </Form>
        <DialogFooter>
          <Button variant='outline' onClick={onClose}>
            Cancel
          </Button>
          <Button
            type='submit'
            form='user-edit-form'
            disabled={updateUser.isPending}
          >
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
