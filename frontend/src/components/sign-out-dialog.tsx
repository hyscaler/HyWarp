import { useNavigate } from '@tanstack/react-router'
import { useLogout } from '@/hooks/use-auth'
import { ConfirmDialog } from '@/components/confirm-dialog'

interface SignOutDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function SignOutDialog({ open, onOpenChange }: SignOutDialogProps) {
  const navigate = useNavigate()
  const logout = useLogout()

  const handleSignOut = () => {
    // Local state is cleared even if the server call fails.
    logout.mutate(undefined, {
      onSettled: () => navigate({ to: '/sign-in', replace: true }),
    })
  }

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title='Sign out'
      desc='You will need to sign in again to see your links.'
      confirmText='Sign out'
      destructive
      isLoading={logout.isPending}
      handleConfirm={handleSignOut}
      className='sm:max-w-sm'
    />
  )
}
