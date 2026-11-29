import { useState } from 'react'
import { Check, Copy, KeyRound } from 'lucide-react'
import { toast } from 'sonner'
import type { NewApiToken } from '@/api/tokens'
import { formatTimestamp } from '@/lib/format'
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
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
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
  const [copied, setCopied] = useState(false)

  function submit(event: React.FormEvent) {
    event.preventDefault()
    const days = expiry === 'never' ? null : Number(expiry)
    create.mutate(
      { name, expiresInDays: days },
      {
        onSuccess: (token) => {
          setMade(token)
          setCopied(false)
          setName('')
        },
        onError: handleServerError,
      }
    )
  }

  async function copy(token: string) {
    await navigator.clipboard.writeText(token)
    setCopied(true)
  }

  return (
    <ContentSection
      title='API tokens'
      desc='Tokens let scripts and other services use the API as you. Send one as Authorization: Bearer <token>.'
    >
      <div className='space-y-6'>
        {made && (
          <Alert>
            <KeyRound />
            <AlertTitle>Copy your new token now</AlertTitle>
            <AlertDescription className='space-y-2'>
              <p>It is shown only this once.</p>
              <div className='flex gap-2'>
                <Input readOnly value={made.token} className='font-mono' />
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
        <form onSubmit={submit} className='flex flex-wrap items-end gap-3'>
          <div className='grid gap-2'>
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
            <Label>Expires</Label>
            <Select value={expiry} onValueChange={setExpiry}>
              <SelectTrigger className='w-36'>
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
        <div className='overflow-x-auto rounded-md border'>
          <Table>
            <TableHeader>
              <TableRow>
                <TableHead>Name</TableHead>
                <TableHead>Token</TableHead>
                <TableHead>Last used</TableHead>
                <TableHead>Expires</TableHead>
                <TableHead className='sticky-end'>
                  <span className='sr-only'>Actions</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {data?.items.length === 0 && (
                <TableRow>
                  <TableCell colSpan={5}>No tokens yet.</TableCell>
                </TableRow>
              )}
              {data?.items.map((token) => (
                <TableRow key={token.id}>
                  <TableCell className='font-medium'>{token.name}</TableCell>
                  <TableCell className='font-mono text-xs'>
                    {token.prefix}...
                  </TableCell>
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
      </div>
    </ContentSection>
  )
}
