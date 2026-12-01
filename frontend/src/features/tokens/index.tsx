import { useState } from 'react'
import { MoreHorizontal } from 'lucide-react'
import { toast } from 'sonner'
import type { ApiToken } from '@/api/tokens'
import { handleServerError } from '@/lib/handle-server-error'
import { matchesQuery } from '@/lib/search'
import { useAllTokens, useRevokeToken } from '@/hooks/use-tokens'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { PageHeader } from '@/components/layout/page-header'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListMessage,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { ListToolbar, SearchField } from '@/components/list/list-toolbar'
import { RelativeTime } from '@/components/relative-time'

const COLUMNS = 6

/** Every API token in use, for admins to revoke. */
export function Tokens() {
  const { data, isPending, isError } = useAllTokens()
  const revoke = useRevokeToken('any')
  const [query, setQuery] = useState('')
  const [revoking, setRevoking] = useState<ApiToken | null>(null)
  const all = data?.items ?? []
  const items = all.filter((token) =>
    matchesQuery(query, token.name, token.user_email, token.prefix)
  )

  let body: React.ReactNode
  if (isPending)
    body = <ListMessage columns={COLUMNS}>Loading tokens...</ListMessage>
  else if (isError) {
    body = (
      <ListMessage columns={COLUMNS}>
        The tokens could not be loaded. Reload the page to try again.
      </ListMessage>
    )
  } else if (all.length === 0) {
    body = (
      <ListMessage columns={COLUMNS}>
        No token is in use. People make their own under Settings, Security.
      </ListMessage>
    )
  } else if (items.length === 0) {
    body = (
      <ListMessage columns={COLUMNS}>
        No token&apos;s name, owner or prefix contains &ldquo;{query.trim()}
        &rdquo;.
      </ListMessage>
    )
  } else {
    body = items.map((token) => (
      <ListRow key={token.id}>
        <ListCell kind='primary'>
          <div className='font-medium wrap-anywhere'>{token.name}</div>
          <div className='font-mono text-xs text-muted-foreground'>
            {token.prefix}...
          </div>
        </ListCell>
        <ListCell label='Owner' className='wrap-anywhere'>
          {token.user_email}
        </ListCell>
        <ListCell label='Created'>
          <RelativeTime seconds={token.created_at} />
        </ListCell>
        <ListCell label='Last used'>
          <RelativeTime seconds={token.last_used_at} />
        </ListCell>
        <ListCell label='Expires'>
          <RelativeTime seconds={token.expires_at} />
        </ListCell>
        <ListCell kind='actions'>
          <DropdownMenu modal={false}>
            <DropdownMenuTrigger asChild>
              <Button
                variant='ghost'
                size='icon'
                className='size-8 pointer-coarse:size-11'
              >
                <MoreHorizontal aria-hidden='true' />
                <span className='sr-only'>Actions for {token.name}</span>
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align='end'>
              <DropdownMenuItem
                variant='destructive'
                onClick={() => setRevoking(token)}
              >
                Revoke
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </ListCell>
      </ListRow>
    ))
  }

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-5 sm:gap-6'>
        <PageHeader
          title='API tokens'
          description='Every token in use on this server. Revoke one that leaked or is no longer needed.'
        />
        <ListToolbar
          search={
            <SearchField
              value={query}
              onChange={setQuery}
              label='Search tokens'
              placeholder='Search names, owners and prefixes'
            />
          }
        />
        <ListTable caption='API tokens'>
          <ListHeader>
            <ListHead>Token</ListHead>
            <ListHead>Owner</ListHead>
            <ListHead>Created</ListHead>
            <ListHead>Last used</ListHead>
            <ListHead>Expires</ListHead>
            <ListHead>
              <span className='sr-only'>Actions</span>
            </ListHead>
          </ListHeader>
          <ListBody>{body}</ListBody>
        </ListTable>
      </Main>
      {revoking && (
        <ConfirmDialog
          open
          onOpenChange={(next) => !next && setRevoking(null)}
          title='Revoke token'
          desc={`Revoke ${revoking.name} of ${revoking.user_email}? Scripts that use it get 401 from now on.`}
          confirmText='Revoke'
          destructive
          isLoading={revoke.isPending}
          handleConfirm={() =>
            revoke.mutate(revoking.id, {
              onSuccess: () => {
                toast.success('Token revoked.')
                setRevoking(null)
              },
              onError: handleServerError,
            })
          }
        />
      )}
    </>
  )
}
