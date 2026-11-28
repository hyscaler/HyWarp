import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { type TakedownValues, takedownSchema } from '@/lib/validation'
import { useTakeDown } from '@/hooks/use-abuse'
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

const FIELDS = ['slug', 'reason'] as const
const EMPTY: TakedownValues = { slug: '', reason: '' }

export function TakeDownDialog({
  open,
  onClose,
}: {
  open: boolean
  onClose: () => void
}) {
  const takeDown = useTakeDown()
  const form = useForm<TakedownValues>({
    resolver: zodResolver(takedownSchema),
    defaultValues: EMPTY,
  })

  function close() {
    form.reset(EMPTY)
    onClose()
  }

  function onSubmit(data: TakedownValues) {
    takeDown.mutate(data, {
      onSuccess: (takedown) => {
        toast.success(`/${takedown.slug} is taken down.`)
        close()
      },
      onError: (error) => {
        if (applyFieldErrors(error, form.setError, FIELDS)) return
        if (hasStatus(error, 409)) {
          form.setError('slug', {
            type: 'server',
            message: 'This link is taken down already.',
          })
          return
        }
        handleServerError(error)
      },
    })
  }

  return (
    <Dialog open={open} onOpenChange={(next) => !next && close()}>
      <DialogContent className='sm:max-w-md'>
        <DialogHeader className='text-start'>
          <DialogTitle>Take down a link</DialogTitle>
          <DialogDescription>
            The link answers 410 Gone until the takedown is lifted. Its creator
            and its workspace&apos;s admins see the reason and cannot change or
            delete the link meanwhile.
          </DialogDescription>
        </DialogHeader>
        <Form {...form}>
          <form
            id='take-down-form'
            onSubmit={form.handleSubmit(onSubmit)}
            className='space-y-4'
          >
            <FormField
              control={form.control}
              name='slug'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Slug</FormLabel>
                  <FormControl>
                    <Input
                      autoComplete='off'
                      placeholder='abc1234'
                      {...field}
                    />
                  </FormControl>
                  <FormDescription>
                    The part after the slash in the short link. Case matters.
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='reason'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Reason</FormLabel>
                  <FormControl>
                    <Input autoComplete='off' {...field} />
                  </FormControl>
                  <FormDescription>
                    Shown to the link&apos;s owners.
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
          </form>
        </Form>
        <DialogFooter>
          <Button variant='outline' onClick={close}>
            Cancel
          </Button>
          <Button
            type='submit'
            form='take-down-form'
            variant='destructive'
            disabled={takeDown.isPending}
          >
            Take down
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
