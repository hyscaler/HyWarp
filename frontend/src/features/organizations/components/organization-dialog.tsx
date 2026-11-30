import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { useNavigate } from '@tanstack/react-router'
import { toast } from 'sonner'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { type OrganizationValues, organizationSchema } from '@/lib/validation'
import { useCreateOrganization } from '@/hooks/use-organizations'
import { useWorkspace } from '@/hooks/use-workspace'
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

const FIELDS = ['name', 'slug'] as const

/** Creates an organization the user owns, switches to it and opens its members. */
export function OrganizationDialog({ onClose }: { onClose: () => void }) {
  const navigate = useNavigate()
  const create = useCreateOrganization()
  const { select } = useWorkspace()
  const form = useForm<OrganizationValues>({
    resolver: zodResolver(organizationSchema),
    defaultValues: { name: '', slug: '' },
  })

  function onSubmit(data: OrganizationValues) {
    create.mutate(
      { name: data.name, ...(data.slug && { slug: data.slug }) },
      {
        onSuccess: (made) => {
          toast.success(`${made.name} is ready. Invite its members.`)
          onClose()
          select(made.id)
          navigate({ to: '/organization', search: { tab: 'members' } })
        },
        onError: (error) => {
          if (applyFieldErrors(error, form.setError, FIELDS)) return
          handleServerError(error)
        },
      }
    )
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-lg'>
        <DialogHeader className='text-start'>
          <DialogTitle>New organization</DialogTitle>
          <DialogDescription>
            An organization shares its links with its members. You become its
            Owner.
          </DialogDescription>
        </DialogHeader>
        <Form {...form}>
          <form
            id='organization-form'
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
                    <Input autoComplete='off' autoFocus {...field} />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='slug'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Address</FormLabel>
                  <FormControl>
                    <Input
                      placeholder='Made from the name'
                      autoComplete='off'
                      spellCheck={false}
                      {...field}
                    />
                  </FormControl>
                  <FormDescription>
                    3 to 40 letters, digits or dashes.
                  </FormDescription>
                  <FormMessage />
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
            form='organization-form'
            disabled={create.isPending}
          >
            Create organization
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
