import { toast } from 'sonner'
import { errorMessage } from '@/api/errors'

/** Shows the problem `detail` (or title) of a failed request as a toast. */
export function handleServerError(error: unknown) {
  toast.error(errorMessage(error))
}
