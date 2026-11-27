import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import type { ShortLink } from '@/api/types'
import { applyFieldErrors } from '@/lib/form-errors'
import { handleServerError } from '@/lib/handle-server-error'
import { type LinkValues, linkSchema } from '@/lib/validation'
import { useCreateLink, useUpdateLink } from '@/hooks/use-links'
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

const FIELDS = ['target_url', 'slug', 'title'] as const

type Props = {
  workspaceId: number
  /** The link to edit; a new link without one. */
  link?: ShortLink
  onClose: () => void
}

/** Creates a link, or edits one. */
export function LinkDialog({ workspaceId, link, onClose }: Props) {
  const createLink = useCreateLink(workspaceId)
  const updateLink = useUpdateLink()
  const form = useForm<LinkValues>({
    resolver: zodResolver(linkSchema),
    defaultValues: {
      target_url: link?.target_url ?? '',
      slug: link?.slug ?? '',
      title: link?.title ?? '',
    },
  })
  const pending = createLink.isPending || updateLink.isPending

  function onError(error: unknown) {
    if (applyFieldErrors(error, form.setError, FIELDS)) return
    handleServerError(error)
  }

  function onSubmit(data: LinkValues) {
    if (link) {
      updateLink.mutate(
        { id: link.id, input: data },
        {
          onSuccess: () => {
            toast.success('Link saved.')
            onClose()
          },
          onError,
        }
      )
      return
    }
    createLink.mutate(
      {
        target_url: data.target_url,
        ...(data.slug && { slug: data.slug }),
        ...(data.title && { title: data.title }),
      },
      {
        onSuccess: (made) => {
          toast.success(`${made.short_url} is ready.`)
          onClose()
        },
        onError,
      }
    )
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-lg'>
        <DialogHeader className='text-start'>
          <DialogTitle>{link ? 'Edit link' : 'New link'}</DialogTitle>
          <DialogDescription>
            {link
              ? 'Changes apply to the next visit: redirects are never cached.'
              : 'Paste the long address. Leave the slug empty to get a short one.'}
          </DialogDescription>
        </DialogHeader>
        <Form {...form}>
          <form
            id='link-form'
            onSubmit={form.handleSubmit(onSubmit)}
            className='space-y-4'
          >
            <FormField
              control={form.control}
              name='target_url'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Destination</FormLabel>
                  <FormControl>
                    <Input
                      type='url'
                      placeholder='https://example.com/a/long/page'
                      autoComplete='off'
                      autoFocus
                      {...field}
                    />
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
                  <FormLabel>Slug</FormLabel>
                  <FormControl>
                    <Input
                      placeholder={link ? undefined : 'Generated'}
                      autoComplete='off'
                      spellCheck={false}
                      {...field}
                    />
                  </FormControl>
                  <FormDescription>
                    Letters, digits, dashes and underscores. Case matters.
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='title'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Title</FormLabel>
                  <FormControl>
                    <Input
                      placeholder='Optional'
                      autoComplete='off'
                      {...field}
                    />
                  </FormControl>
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
          <Button type='submit' form='link-form' disabled={pending}>
            {link ? 'Save' : 'Create link'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
