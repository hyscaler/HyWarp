import { toast } from 'sonner'
import type { User } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import { useDeleteUser } from '@/hooks/use-users'
import { ConfirmDialog } from '@/components/confirm-dialog'

const AFTERWARDS =
  'An admin can restore the account later. An organization they are the only owner of passes to its longest-standing admin or member, or is deleted when nobody else is in it.'

export function UserDeleteDialog({
  user,
  onClose,
}: {
  user: User
  onClose: () => void
}) {
  const deleteUser = useDeleteUser()

  return (
    <ConfirmDialog
      open
      onOpenChange={(next) => !next && onClose()}
      title='Delete user'
      desc={`Delete ${user.name} (${user.email})? ${AFTERWARDS}`}
      confirmText='Delete'
      destructive
      isLoading={deleteUser.isPending}
      handleConfirm={() =>
        deleteUser.mutate(user.id, {
          onSuccess: () => {
            toast.success('User deleted.')
            onClose()
          },
          onError: handleServerError,
        })
      }
    />
  )
}
