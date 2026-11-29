import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { type BlockHostValues, blockHostSchema } from '@/lib/validation'
import { useBlockHost } from '@/hooks/use-abuse'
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

const FIELDS = ['pattern', 'reason'] as const
const EMPTY: BlockHostValues = { pattern: '', reason: '' }

export function BlockHostDialog({
  open,
  onClose,
}: {
  open: boolean
  onClose: () => void
}) {
  const block = useBlockHost()
  const form = useForm<BlockHostValues>({
    resolver: zodResolver(blockHostSchema),
    defaultValues: EMPTY,
  })

  function close() {
    form.reset(EMPTY)
    onClose()
  }

  function onSubmit(data: BlockHostValues) {
    block.mutate(data, {
      onSuccess: (host) => {
        toast.success(`${host.pattern} is blocked.`)
        close()
      },
      onError: (error) => {
        if (applyFieldErrors(error, form.setError, FIELDS)) return
        if (hasStatus(error, 409)) {
          form.setError('pattern', {
            type: 'server',
            message: 'This host is blocked already.',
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
          <DialogTitle>Block a host</DialogTitle>
          <DialogDescription>
            No link may point at it or any of its subdomains, and links that
            already do stop redirecting at once.
          </DialogDescription>
        </DialogHeader>
        <Form {...form}>
          <form
            id='block-host-form'
            onSubmit={form.handleSubmit(onSubmit)}
            className='space-y-4'
          >
            <FormField
              control={form.control}
              name='pattern'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Host</FormLabel>
                  <FormControl>
                    <Input
                      autoComplete='off'
                      placeholder='phishing.example'
                      {...field}
                    />
                  </FormControl>
                  <FormDescription>
                    Write international names in their xn-- form.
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
                  <FormLabel>Reason (optional)</FormLabel>
                  <FormControl>
                    <Input autoComplete='off' {...field} />
                  </FormControl>
                  <FormDescription>Shown to other admins.</FormDescription>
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
            form='block-host-form'
            disabled={block.isPending}
          >
            Block host
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
