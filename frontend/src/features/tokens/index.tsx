import { toast } from 'sonner'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { useAllTokens, useRevokeToken } from '@/hooks/use-tokens'
import { Button } from '@/components/ui/button'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'

/** Every API token in use, for admins to revoke. */
export function Tokens() {
  const { data, isPending, isError } = useAllTokens()
  const revoke = useRevokeToken('any')
  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        <div>
          <h1 className='text-2xl font-bold tracking-tight'>API tokens</h1>
          <p className='text-muted-foreground'>
            Every token in use. Revoke one that leaked or is no longer needed.
          </p>
        </div>
        <div className='overflow-x-auto rounded-md border'>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Owner</TableHead>
                <TableHead>Name</TableHead>
                <TableHead>Token</TableHead>
                <TableHead>Created</TableHead>
                <TableHead>Last used</TableHead>
                <TableHead>Expires</TableHead>
                <TableHead className='sticky-end'>
                  <span className='sr-only'>Actions</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {isPending && (
                <TableRow>
                  <TableCell colSpan={7}>Loading tokens...</TableCell>
                </TableRow>
              )}
              {isError && (
                <TableRow>
                  <TableCell colSpan={7}>
                    The tokens could not be loaded.
                  </TableCell>
                </TableRow>
              )}
              {data?.items.map((token) => (
                <TableRow key={token.id}>
                  <TableCell>{token.user_email}</TableCell>
                  <TableCell className='font-medium'>{token.name}</TableCell>
                  <TableCell className='font-mono text-xs'>
                    {token.prefix}...
                  </TableCell>
                  <TableCell>{formatTimestamp(token.created_at)}</TableCell>
                  <TableCell>{formatTimestamp(token.last_used_at)}</TableCell>
                  <TableCell>
                    {token.expires_at
                      ? formatTimestamp(token.expires_at)
                      : 'Never'}
                  </TableCell>
                  <TableCell className='sticky-end text-end'>
                    <Button
                      variant='outline'
                      size='sm'
                      disabled={revoke.isPending}
                      onClick={() =>
                        revoke.mutate(token.id, {
                          onSuccess: () => toast.success('Token revoked.'),
                          onError: handleServerError,
                        })
                      }
                    >
                      Revoke
                    </Button>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      </Main>
    </>
  )
}
