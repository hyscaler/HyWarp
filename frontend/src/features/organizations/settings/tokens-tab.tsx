import { useState } from 'react'
import { Check, Copy, KeyRound } from 'lucide-react'
import { toast } from 'sonner'
import { isApiError } from '@/api/errors'
import type {
  NewOrganizationToken,
  OrganizationToken,
  OrganizationTokenRole,
} from '@/api/tokens'
import type { Workspace } from '@/api/types'
import { formatTimestamp } from '@/lib/format'
import { handleServerError } from '@/lib/handle-server-error'
import { DAYS_PROBLEM, parseDays, TOKEN_ROLES } from '@/lib/org-settings'
import {
  useCreateOrganizationToken,
  useOrganizationTokens,
  useRevokeOrganizationToken,
} from '@/hooks/use-tokens'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
import { ConfirmDialog } from '@/components/confirm-dialog'
import { WorkspaceRoleSelect } from './role-select'

/** The API tokens that act in the organization, for admins and owners. */
export function TokensTab({ organization }: { organization: Workspace }) {
  const tokens = useOrganizationTokens(organization.id, true)
  const create = useCreateOrganizationToken(organization.id)
  const revoke = useRevokeOrganizationToken(organization.id)
  const [name, setName] = useState('')
  const [role, setRole] = useState<OrganizationTokenRole>('member')
  const [days, setDays] = useState('')
  const [problems, setProblems] = useState<Record<string, string>>({})
  const [made, setMade] = useState<NewOrganizationToken | null>(null)
  const [copied, setCopied] = useState(false)
  const [revoking, setRevoking] = useState<OrganizationToken | null>(null)
  const items = tokens.data?.items ?? []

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
          setMade(token)
          setCopied(false)
          setName('')
          setDays('')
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

  function copy(secret: string) {
    navigator.clipboard.writeText(secret).then(
      () => setCopied(true),
      () =>
        toast.error('Copying is not allowed here. Select the token instead.')
    )
  }

  let note: string | null = null
  if (tokens.isPending) note = 'Loading tokens...'
  else if (tokens.isError) note = 'The tokens could not be loaded.'
  else if (items.length === 0) note = 'No tokens yet.'

  return (
    <section className='flex flex-col gap-4' aria-labelledby='tokens-heading'>
      <div>
        <h2 id='tokens-heading' className='text-lg font-semibold'>
          API tokens
        </h2>
        <p className='text-sm text-muted-foreground'>
          A token lets a script or service work in {organization.name} on links,
          tags and statistics, with the permissions of its role. Send it as
          Authorization: Bearer followed by the token.
        </p>
      </div>
      {made && (
        <Alert>
          <KeyRound aria-hidden='true' />
          <AlertTitle>Copy the token for {made.name} now</AlertTitle>
          <AlertDescription className='space-y-2'>
            <p>It is shown only this once and will not be shown again.</p>
            <div className='flex gap-2'>
              <Input
                readOnly
                aria-label='New token'
                value={made.token}
                className='font-mono'
                onFocus={(event) => event.target.select()}
              />
              <Button
                type='button'
                variant='outline'
                size='icon'
                onClick={() => copy(made.token)}
              >
                {copied ? <Check /> : <Copy />}
                <span className='sr-only'>Copy</span>
              </Button>
            </div>
          </AlertDescription>
        </Alert>
      )}
      <form onSubmit={submit} className='flex flex-wrap items-start gap-3'>
        <div className='grid gap-2'>
          <Label htmlFor='org-token-name'>Name</Label>
          <Input
            id='org-token-name'
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder='Deploy script'
            autoComplete='off'
            required
            aria-invalid={Boolean(problems.name)}
          />
          {problems.name && (
            <p className='text-sm text-destructive'>{problems.name}</p>
          )}
        </div>
        <div className='grid gap-2'>
          <Label>Role</Label>
          <WorkspaceRoleSelect
            roles={TOKEN_ROLES}
            value={role}
            onChange={(next) => setRole(next as OrganizationTokenRole)}
            label='Role'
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
            className='w-40'
            value={days}
            onChange={(event) => setDays(event.target.value)}
            placeholder='Never'
            aria-invalid={Boolean(problems.expires_in_days)}
          />
          {problems.expires_in_days && (
            <p className='text-sm text-destructive'>
              {problems.expires_in_days}
            </p>
          )}
        </div>
        <Button className='mt-6' disabled={create.isPending}>
          Create token
        </Button>
      </form>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Role</TableHead>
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
            {note && (
              <TableRow>
                <TableCell
                  colSpan={7}
                  className='h-16 text-center text-muted-foreground'
                >
                  {note}
                </TableCell>
              </TableRow>
            )}
            {items.map((token) => (
              <TableRow key={token.id}>
                <TableCell className='font-medium'>{token.name}</TableCell>
                <TableCell className='capitalize'>{token.role}</TableCell>
                <TableCell className='font-mono text-xs'>
                  {token.prefix}...
                </TableCell>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(token.created_at)}
                </TableCell>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(token.last_used_at)}
                </TableCell>
                <TableCell className='text-nowrap'>
                  {formatTimestamp(token.expires_at)}
                </TableCell>
                <TableCell className='sticky-end text-end'>
                  <Button
                    variant='outline'
                    size='sm'
                    onClick={() => setRevoking(token)}
                  >
                    Revoke
                    <span className='sr-only'> {token.name}</span>
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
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
