import { useState } from 'react'
import { toast } from 'sonner'
import { hasStatus } from '@/api/errors'
import { handleServerError } from '@/lib/handle-server-error'
import { useDeletedLinks, useRestoreLink } from '@/hooks/use-links'
import { Button } from '@/components/ui/button'
import { ListPager } from '@/components/list/list-pager'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { RelativeTime } from '@/components/relative-time'
import { ShortLinkText } from '@/components/short-link'

const PER_PAGE = 10

/** A workspace's deleted links, for its admins and owners to restore. */
export function DeletedLinks({
  workspaceId,
  visible,
}: {
  workspaceId: number
  visible: boolean
}) {
  const [page, setPage] = useState(1)
  const { data } = useDeletedLinks(workspaceId, page, PER_PAGE, visible)
  const restore = useRestoreLink()
  if (!visible || !data || data.total === 0) return null

  return (
    <section
      className='flex flex-col gap-3 pt-4'
      aria-labelledby='deleted-links'
    >
      <div>
        <h2 id='deleted-links' className='text-base font-semibold'>
          Deleted links
        </h2>
        <p className='text-sm text-muted-foreground'>
          They redirect nowhere and their slugs are free. Restore one to bring
          it back as it was.
        </p>
      </div>
      <ListTable caption='Deleted links'>
        <ListHeader>
          <ListHead>Short link</ListHead>
          <ListHead>Destination</ListHead>
          <ListHead>Deleted</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>
          {data.items.map((link) => (
            <ListRow key={link.id}>
              <ListCell kind='primary'>
                <ShortLinkText url={link.short_url} />
              </ListCell>
              <ListCell
                label='Destination'
                className='text-muted-foreground md:max-w-80 md:truncate'
              >
                <span className='truncate' title={link.target_url}>
                  {link.target_url}
                </span>
              </ListCell>
              <ListCell label='Deleted'>
                <RelativeTime seconds={link.deleted_at} />
              </ListCell>
              <ListCell kind='actions'>
                <Button
                  variant='outline'
                  size='sm'
                  disabled={restore.isPending}
                  onClick={() =>
                    restore.mutate(link.id, {
                      onSuccess: () =>
                        toast.success(`${link.slug} is restored.`),
                      onError: (error) =>
                        hasStatus(error, 409)
                          ? toast.error(
                              `Another link uses ${link.slug} now. Rename that one first.`
                            )
                          : handleServerError(error),
                    })
                  }
                >
                  Restore<span className='sr-only'> {link.slug}</span>
                </Button>
              </ListCell>
            </ListRow>
          ))}
        </ListBody>
      </ListTable>
      <ListPager
        label='Deleted links'
        noun={['deleted link', 'deleted links']}
        page={page}
        total={data.total}
        perPage={data.per_page}
        onPage={setPage}
      />
    </section>
  )
}
