import { useState } from 'react'
import { KeyRound } from 'lucide-react'
import { toast } from 'sonner'
import type { NewApiToken } from '@/api/tokens'
import { handleServerError } from '@/lib/handle-server-error'
import { useCreateToken, useMyTokens, useRevokeToken } from '@/hooks/use-tokens'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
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
import { ContentSection } from '../components/content-section'

const EXPIRY = [
  { value: '30', label: '30 days' },
  { value: '90', label: '90 days' },
  { value: '365', label: 'A year' },
  { value: 'never', label: 'Never' },
]

export function SettingsTokens() {
  const { data } = useMyTokens()
  const create = useCreateToken()
  const revoke = useRevokeToken('mine')
  const [name, setName] = useState('')
  const [expiry, setExpiry] = useState('90')
  const [made, setMade] = useState<NewApiToken | null>(null)

  function submit(event: React.FormEvent) {
    event.preventDefault()
    const days = expiry === 'never' ? null : Number(expiry)
    create.mutate(
      { name, expiresInDays: days },
      {
        onSuccess: (token) => {
          setMade(token)
          setName('')
        },
        onError: handleServerError,
      }
    )
  }

  return (
    <ContentSection
      title='API tokens'
      desc='Tokens let scripts and other services use the API as you. Send one as Authorization: Bearer <token>.'
    >
      <div className='space-y-6'>
        {made && (
          <Alert>
            <KeyRound aria-hidden='true' />
            <AlertTitle>Copy your new token now</AlertTitle>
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
        <form
          onSubmit={submit}
          className='flex flex-wrap items-end gap-3 rounded-xl border bg-card p-4'
        >
          <div className='grid min-w-48 flex-1 gap-2'>
            <Label htmlFor='token-name'>Name</Label>
            <Input
              id='token-name'
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder='Deploy script'
              required
            />
          </div>
          <div className='grid gap-2'>
            <span className='text-sm font-medium'>Expires</span>
            <Select value={expiry} onValueChange={setExpiry}>
              <SelectTrigger className='w-36' aria-label='Expires'>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {EXPIRY.map((e) => (
                  <SelectItem key={e.value} value={e.value}>
                    {e.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <Button disabled={create.isPending}>Create token</Button>
        </form>
        <ListTable caption='Your API tokens'>
          <ListHeader>
            <ListHead>Token</ListHead>
            <ListHead>Last used</ListHead>
            <ListHead>Expires</ListHead>
            <ListHead>
              <span className='sr-only'>Actions</span>
            </ListHead>
          </ListHeader>
          <ListBody>
            {data?.items.length === 0 && (
              <ListMessage columns={4}>
                No tokens yet. Make one for a script that uses the API as you.
              </ListMessage>
            )}
            {data?.items.map((token) => (
              <ListRow key={token.id}>
                <ListCell kind='primary'>
                  <div className='font-medium wrap-anywhere'>{token.name}</div>
                  <div className='font-mono text-xs text-muted-foreground'>
                    {token.prefix}...
                  </div>
                </ListCell>
                <ListCell label='Last used'>
                  <RelativeTime seconds={token.last_used_at} />
                </ListCell>
                <ListCell label='Expires'>
                  <RelativeTime seconds={token.expires_at} />
                </ListCell>
                <ListCell kind='actions'>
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
                    Revoke<span className='sr-only'> {token.name}</span>
                  </Button>
                </ListCell>
              </ListRow>
            ))}
          </ListBody>
        </ListTable>
      </div>
    </ContentSection>
  )
}
