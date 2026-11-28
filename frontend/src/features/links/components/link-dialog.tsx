import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { toast } from 'sonner'
import type { ShortLink } from '@/api/types'
import { applyFieldErrors } from '@/lib/form-errors'
import { fromLocalInput, toLocalInput } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { type LinkValues, linkSchema } from '@/lib/validation'
import { useCreateLink, useUpdateLink } from '@/hooks/use-links'
import { useTags } from '@/hooks/use-tags'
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
import { TagInput } from './tag-input'

const FIELDS = ['target_url', 'slug', 'title', 'expires_at', 'tags'] as const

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
  const workspaceTags = useTags(workspaceId)
  const form = useForm<LinkValues>({
    resolver: zodResolver(linkSchema),
    defaultValues: {
      target_url: link?.target_url ?? '',
      slug: link?.slug ?? '',
      title: link?.title ?? '',
      expires_at: toLocalInput(link?.expires_at),
      disabled: link?.disabled ?? false,
      tags: link?.tags ?? [],
    },
  })
  const pending = createLink.isPending || updateLink.isPending

  function onError(error: unknown) {
    if (applyFieldErrors(error, form.setError, FIELDS)) return
    handleServerError(error)
  }

  function onSubmit(data: LinkValues) {
    if (link) {
      // The picker has minutes only: an expiry left alone is not sent, so
      // an expired link can still be edited.
      const expiry =
        data.expires_at === toLocalInput(link.expires_at)
          ? {}
          : { expires_at: fromLocalInput(data.expires_at) }
      updateLink.mutate(
        {
          id: link.id,
          input: {
            target_url: data.target_url,
            slug: data.slug,
            title: data.title,
            disabled: data.disabled,
            tags: data.tags,
            ...expiry,
          },
        },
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
        ...(data.expires_at && { expires_at: fromLocalInput(data.expires_at) }),
        ...(data.disabled && { disabled: true }),
        ...(data.tags.length > 0 && { tags: data.tags }),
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
            <FormField
              control={form.control}
              name='tags'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Tags</FormLabel>
                  <FormControl>
                    <TagInput
                      value={field.value}
                      onChange={field.onChange}
                      suggestions={(workspaceTags.data?.items ?? []).map(
                        (tag) => tag.name
                      )}
                    />
                  </FormControl>
                  <FormDescription>
                    Optional labels to filter links by. A new name makes a new
                    tag for everyone in the workspace.
                  </FormDescription>
                  <FormMessage />
                </FormItem>
              )}
            />
            <FormField
              control={form.control}
              name='expires_at'
              render={({ field }) => (
                <FormItem>
                  <FormLabel>Expires</FormLabel>
                  <FormControl>
                    <Input type='datetime-local' {...field} />
                  </FormControl>
                  <FormDescription>
                    Optional, in your time zone. After it the link answers 410
                    Gone and keeps its slug.
                  </FormDescription>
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
                      A disabled link answers 410 Gone until it is enabled.
                    </FormDescription>
                  </div>
                  <FormControl>
                    <Switch
                      checked={field.value}
                      onCheckedChange={field.onChange}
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
          <Button type='submit' form='link-form' disabled={pending}>
            {link ? 'Save' : 'Create link'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
