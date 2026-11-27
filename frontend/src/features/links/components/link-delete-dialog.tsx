import { toast } from 'sonner'
import type { ShortLink } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import { useDeleteLink } from '@/hooks/use-links'
import { ConfirmDialog } from '@/components/confirm-dialog'

export function LinkDeleteDialog({
  link,
  onClose,
}: {
  link: ShortLink
  onClose: () => void
}) {
  const deleteLink = useDeleteLink()
  return (
    <ConfirmDialog
      open
      onOpenChange={(next) => !next && onClose()}
      title='Delete link'
      desc={`Delete ${link.short_url}? It stops redirecting at once and its slug is free for others. An admin or owner of the workspace can restore it.`}
      confirmText='Delete'
      destructive
      isLoading={deleteLink.isPending}
      handleConfirm={() =>
        deleteLink.mutate(link.id, {
          onSuccess: () => {
            toast.success('Link deleted.')
            onClose()
          },
          onError: handleServerError,
        })
      }
    />
  )
}
