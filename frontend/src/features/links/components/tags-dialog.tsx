import { useState } from 'react'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import type { Tag } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import { checkTagName } from '@/lib/tags'
import {
  useCreateTag,
  useDeleteTag,
  useDeletedTags,
  useRenameTag,
  useRestoreTag,
  useTags,
} from '@/hooks/use-tags'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'

/** What went wrong with a tag name, as a message for a toast. */
function nameProblem(error: unknown): void {
  if (hasStatus(error, 422)) {
    toast.error('That name is taken or not valid.')
  } else if (hasStatus(error, 409)) {
    toast.error('Another tag has that name now. Rename that one first.')
  } else {
    handleServerError(error)
  }
}

/** Creates, renames, deletes and restores a workspace's tags: for admins and owners. */
export function TagsDialog({
  workspaceId,
  onClose,
}: {
  workspaceId: number
  onClose: () => void
}) {
  const tags = useTags(workspaceId)
  const deleted = useDeletedTags(workspaceId, true)
  const create = useCreateTag(workspaceId)
  const rename = useRenameTag()
  const remove = useDeleteTag()
  const restore = useRestoreTag()
  const [name, setName] = useState('')
  const [editing, setEditing] = useState<{ id: number; name: string } | null>(
    null
  )
  const problem = name.trim() === '' ? null : checkTagName(name)
  const busy =
    create.isPending ||
    rename.isPending ||
    remove.isPending ||
    restore.isPending

  function save(tag: Tag, next: string) {
    const error = checkTagName(next)
    if (error) {
      toast.error(error)
      return
    }
    rename.mutate(
      { id: tag.id, name: next.trim() },
      {
        onSuccess: () => {
          toast.success('Tag renamed.')
          setEditing(null)
        },
        onError: nameProblem,
      }
    )
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-2xl'>
        <DialogHeader className='text-start'>
          <DialogTitle>Tags</DialogTitle>
          <DialogDescription>
            Tags label links in this workspace. Renaming a tag changes it on
            every link. A deleted tag is hidden on its links, and restoring it
            brings it back.
          </DialogDescription>
        </DialogHeader>
        <form
          className='flex gap-2'
          onSubmit={(event) => {
            event.preventDefault()
            if (name.trim() === '' || problem) return
            create.mutate(name.trim(), {
              onSuccess: () => {
                toast.success('Tag created.')
                setName('')
              },
              onError: nameProblem,
            })
          }}
        >
          <Input
            aria-label='New tag'
            placeholder='New tag'
            autoComplete='off'
            value={name}
            onChange={(event) => setName(event.target.value)}
          />
          <Button type='submit' disabled={busy || name.trim() === ''}>
            Add
          </Button>
        </form>
        {problem && <p className='text-sm text-destructive'>{problem}</p>}
        {tags.isPending && <p className='text-sm'>Loading tags...</p>}
        {tags.isError && (
          <p className='text-sm'>The tags could not be loaded.</p>
        )}
        {tags.data && tags.data.items.length === 0 && (
          <p className='text-sm text-muted-foreground'>No tags yet.</p>
        )}
        {tags.data && tags.data.items.length > 0 && (
          <div className='max-h-72 overflow-auto rounded-md border'>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Name</TableHead>
                  <TableHead className='text-end'>Links</TableHead>
                  <TableHead>
                    <span className='sr-only'>Actions</span>
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {tags.data.items.map((tag) => (
                  <TableRow key={tag.id}>
                    <TableCell>
                      {editing?.id === tag.id ? (
                        <form
                          className='flex gap-2'
                          onSubmit={(event) => {
                            event.preventDefault()
                            save(tag, editing.name)
                          }}
                        >
                          <Input
                            aria-label={`New name of ${tag.name}`}
                            autoFocus
                            value={editing.name}
                            onChange={(event) =>
                              setEditing({
                                id: tag.id,
                                name: event.target.value,
                              })
                            }
                          />
                          <Button type='submit' size='sm' disabled={busy}>
                            Save
                          </Button>
                          <Button
                            type='button'
                            size='sm'
                            variant='outline'
                            onClick={() => setEditing(null)}
                          >
                            Cancel
                          </Button>
                        </form>
                      ) : (
                        tag.name
                      )}
                    </TableCell>
                    <TableCell className='text-end tabular-nums'>
                      {tag.links}
                    </TableCell>
                    <TableCell className='text-end text-nowrap'>
                      <Button
                        variant='ghost'
                        size='sm'
                        onClick={() =>
                          setEditing({ id: tag.id, name: tag.name })
                        }
                      >
                        Rename
                      </Button>
                      <Button
                        variant='ghost'
                        size='sm'
                        className='text-destructive'
                        disabled={busy}
                        onClick={() =>
                          remove.mutate(tag.id, {
                            onSuccess: () =>
                              toast.success(`${tag.name} is deleted.`),
                            onError: handleServerError,
                          })
                        }
                      >
                        Delete
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        )}
        {deleted.data && deleted.data.items.length > 0 && (
          <section className='flex flex-col gap-2'>
            <h3 className='text-sm font-semibold'>Deleted tags</h3>
            <ul className='divide-y rounded-md border'>
              {deleted.data.items.map((tag) => (
                <li
                  key={tag.id}
                  className='flex items-center justify-between gap-2 px-3 py-2 text-sm'
                >
                  <span>{tag.name}</span>
                  <Button
                    variant='outline'
                    size='sm'
                    disabled={busy}
                    onClick={() =>
                      restore.mutate(tag.id, {
                        onSuccess: () =>
                          toast.success(`${tag.name} is restored.`),
                        onError: nameProblem,
                      })
                    }
                  >
                    Restore
                  </Button>
                </li>
              ))}
            </ul>
          </section>
        )}
      </DialogContent>
    </Dialog>
  )
}
