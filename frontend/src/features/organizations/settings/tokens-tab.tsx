import { useState } from 'react'
import { KeyRound, MoreHorizontal, Plus } from 'lucide-react'
import { toast } from 'sonner'
import { isApiError } from '@/api/errors'
import type {
  NewOrganizationToken,
  OrganizationToken,
  OrganizationTokenRole,
} from '@/api/tokens'
import type { Workspace } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import { DAYS_PROBLEM, parseDays, TOKEN_ROLES } from '@/lib/org-settings'
import {
  useCreateOrganizationToken,
  useOrganizationTokens,
  useRevokeOrganizationToken,
} from '@/hooks/use-tokens'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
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
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { ConfirmDialog } from '@/components/confirm-dialog'
import {
  ListBody,
  ListCell,
  ListHead,
  ListHeader,
  ListMessage,
  ListRow,
  ListTable,
} from '@/components/list/list-table'
import { RelativeTime } from '@/components/relative-time'
import { CopyButton } from '@/components/short-link'
import { WorkspaceRoleSelect } from './role-select'

const COLUMNS = 6

/** The form that makes a token, in a dialog. */
function NewTokenDialog({
  organization,
  onClose,
  onMade,
}: {
  organization: Workspace
  onClose: () => void
  onMade: (token: NewOrganizationToken) => void
}) {
  const create = useCreateOrganizationToken(organization.id)
  const [name, setName] = useState('')
  const [role, setRole] = useState<OrganizationTokenRole>('member')
  const [days, setDays] = useState('')
  const [problems, setProblems] = useState<Record<string, string>>({})

  function submit(event: React.FormEvent) {
    event.preventDefault()
    const expires = parseDays(days)
    if (expires === undefined) {
      setProblems({ expires_in_days: DAYS_PROBLEM })
      return
    }
    setProblems({})
    create.mutate(
      { name, role, expires_in_days: expires },
      {
        onSuccess: (token) => {
          onMade(token)
          onClose()
        },
        onError: (error) => {
          if (isApiError(error) && Object.keys(error.errors).length > 0) {
            setProblems(error.errors)
            return
          }
          handleServerError(error)
        },
      }
    )
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-lg'>
        <DialogHeader className='text-start'>
          <DialogTitle>New API token</DialogTitle>
          <DialogDescription>
            It works in {organization.name} with the permissions of its role,
            and is shown once, right after it is made.
          </DialogDescription>
        </DialogHeader>
        <form
          id='org-token-form'
          onSubmit={submit}
          noValidate
          className='grid gap-4'
        >
          <div className='grid gap-2'>
            <Label htmlFor='org-token-name'>Name</Label>
            <Input
              id='org-token-name'
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder='Deploy script'
              autoComplete='off'
              autoFocus
              required
              aria-invalid={Boolean(problems.name)}
              aria-describedby={
                problems.name ? 'org-token-name-problem' : undefined
              }
            />
            {problems.name && (
              <p
                id='org-token-name-problem'
                className='text-sm text-destructive'
              >
                {problems.name}
              </p>
            )}
          </div>
          <div className='grid gap-4 sm:grid-cols-2'>
            <div className='grid gap-2'>
              <span className='text-sm font-medium'>Role</span>
              <WorkspaceRoleSelect
                roles={TOKEN_ROLES}
                value={role}
                onChange={(next) => setRole(next as OrganizationTokenRole)}
                label='Role of the token'
              />
              {problems.role && (
                <p className='text-sm text-destructive'>{problems.role}</p>
              )}
            </div>
            <div className='grid gap-2'>
              <Label htmlFor='org-token-days'>Expires in days</Label>
              <Input
                id='org-token-days'
                inputMode='numeric'
                value={days}
                onChange={(event) => setDays(event.target.value)}
                placeholder='Never'
                aria-invalid={Boolean(problems.expires_in_days)}
                aria-describedby='org-token-days-hint'
              />
              <p
                id='org-token-days-hint'
                className={
                  problems.expires_in_days
                    ? 'text-sm text-destructive'
                    : 'text-sm text-muted-foreground'
                }
              >
                {problems.expires_in_days ??
                  'Empty for a token that never expires.'}
              </p>
            </div>
          </div>
        </form>
        <DialogFooter>
          <Button variant='outline' onClick={onClose}>
            Cancel
          </Button>
          <Button
            type='submit'
            form='org-token-form'
            disabled={create.isPending}
          >
            Create token
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/** The API tokens that act in the organization, for admins and owners. */
export function TokensTab({ organization }: { organization: Workspace }) {
  const tokens = useOrganizationTokens(organization.id, true)
  const revoke = useRevokeOrganizationToken(organization.id)
  const [creating, setCreating] = useState(false)
  const [made, setMade] = useState<NewOrganizationToken | null>(null)
  const [revoking, setRevoking] = useState<OrganizationToken | null>(null)
  const items = tokens.data?.items ?? []

  let note: string | null = null
  if (tokens.isPending) note = 'Loading tokens...'
  else if (tokens.isError) {
    note = 'The tokens could not be loaded. Reload the page to try again.'
  } else if (items.length === 0) {
    note = 'No tokens yet. Make one for a script or service that works here.'
  }

  return (
    <section className='flex flex-col gap-4' aria-labelledby='tokens-heading'>
      <div className='flex flex-wrap items-end justify-between gap-3'>
        <div className='max-w-2xl'>
          <h2 id='tokens-heading' className='text-base font-semibold'>
            API tokens
          </h2>
          <p className='text-sm text-muted-foreground'>
            A token lets a script or service work in {organization.name} on
            links, tags and statistics, with the permissions of its role. Send
            it as <code>Authorization: Bearer</code> followed by the token.
          </p>
        </div>
        <Button onClick={() => setCreating(true)}>
          <Plus aria-hidden='true' /> New token
        </Button>
      </div>
      {made && (
        <Alert>
          <KeyRound aria-hidden='true' />
          <AlertTitle>Copy the token for {made.name} now</AlertTitle>
          <AlertDescription className='space-y-2'>
            <p>It is shown only this once.</p>
            <div className='flex w-full items-center gap-2'>
              <Input
                readOnly
                aria-label='New token'
                value={made.token}
                className='font-mono text-xs'
                onFocus={(event) => event.target.select()}
              />
              <CopyButton
                text={made.token}
                label='Copy the new token'
                copiedText='Token copied.'
                variant='outline'
              />
            </div>
          </AlertDescription>
        </Alert>
      )}
      <ListTable caption={`API tokens of ${organization.name}`}>
        <ListHeader>
          <ListHead>Token</ListHead>
          <ListHead>Role</ListHead>
          <ListHead>Created</ListHead>
          <ListHead>Last used</ListHead>
          <ListHead>Expires</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>
          {note && <ListMessage columns={COLUMNS}>{note}</ListMessage>}
          {items.map((token) => (
            <ListRow key={token.id}>
              <ListCell kind='primary'>
                <div className='font-medium wrap-anywhere'>{token.name}</div>
                <div className='font-mono text-xs text-muted-foreground'>
                  {token.prefix}...
                </div>
              </ListCell>
              <ListCell label='Role' className='capitalize'>
                {token.role}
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
          ))}
        </ListBody>
      </ListTable>
      {creating && (
        <NewTokenDialog
          organization={organization}
          onClose={() => setCreating(false)}
          onMade={setMade}
        />
      )}
      {revoking && (
        <ConfirmDialog
          open
          onOpenChange={(open) => !open && setRevoking(null)}
          title={`Revoke ${revoking.name}?`}
          desc='Anything that uses this token stops working at once. Revoking is permanent: a revoked token cannot be brought back, only replaced with a new one.'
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
    </section>
  )
}
