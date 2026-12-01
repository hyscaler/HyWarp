import { useState } from 'react'
import { toast } from 'sonner'
import { handleServerError } from '@/lib/handle-server-error'
import { useDeletedUsers, useRestoreUser } from '@/hooks/use-deleted-users'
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

const PER_PAGE = 10

/** Deleted users, newest first, each with a way back. */
export function DeletedUsers() {
  const [page, setPage] = useState(1)
  const { data } = useDeletedUsers(page, PER_PAGE)
  const restore = useRestoreUser()
  if (!data || data.total === 0) return null

  return (
    <section
      className='flex flex-col gap-3 pt-4'
      aria-labelledby='deleted-users'
    >
      <h2 id='deleted-users' className='text-base font-semibold'>
        Deleted users
      </h2>
      <ListTable caption='Deleted users'>
        <ListHeader>
          <ListHead>User</ListHead>
          <ListHead>Deleted</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>
          {data.items.map(({ user, deleted_at }) => (
            <ListRow key={user.id}>
              <ListCell kind='primary'>
                <div className='font-medium'>{user.name}</div>
                <div className='text-sm wrap-anywhere text-muted-foreground'>
                  {user.email}
                </div>
              </ListCell>
              <ListCell label='Deleted'>
                <RelativeTime seconds={deleted_at} />
              </ListCell>
              <ListCell kind='actions'>
                <Button
                  variant='outline'
                  size='sm'
                  disabled={restore.isPending}
                  onClick={() =>
                    restore.mutate(user.id, {
                      onSuccess: () =>
                        toast.success(`${user.name} is restored.`),
                      onError: handleServerError,
                    })
                  }
                >
                  Restore<span className='sr-only'> {user.name}</span>
                </Button>
              </ListCell>
            </ListRow>
          ))}
        </ListBody>
      </ListTable>
      <ListPager
        label='Deleted users'
        noun={['deleted user', 'deleted users']}
        page={page}
        total={data.total}
        perPage={data.per_page}
        onPage={setPage}
      />
    </section>
  )
}
