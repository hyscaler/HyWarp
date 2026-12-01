import { useState } from 'react'
import { toast } from 'sonner'
import { isApiError } from '@/api/errors'
import type { Workspace } from '@/api/types'
import { handleServerError } from '@/lib/handle-server-error'
import { DAYS_PROBLEM, linkDefaultsInput, parseDays } from '@/lib/org-settings'
import { useSetLinkDefaults } from '@/hooks/use-organizations'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Switch } from '@/components/ui/switch'

/** What a new link in the organization starts with, for admins and owners. */
export function DefaultsTab({ organization }: { organization: Workspace }) {
  const saved = organization.link_defaults
  const save = useSetLinkDefaults(organization.id)
  const [days, setDays] = useState(
    saved?.expiry_days == null ? '' : String(saved.expiry_days)
  )
  const [mobileOnly, setMobileOnly] = useState(saved?.mobile_only ?? false)
  const [memberSlugs, setMemberSlugs] = useState(
    saved?.members_custom_slugs ?? true
  )
  const [problem, setProblem] = useState<string | null>(null)

  function submit(event: React.FormEvent) {
    event.preventDefault()
    const parsed = parseDays(days)
    if (parsed === undefined) {
      setProblem(DAYS_PROBLEM)
      return
    }
    setProblem(null)
    save.mutate(
      linkDefaultsInput(parsed, {
        mobile_only: mobileOnly,
        members_custom_slugs: memberSlugs,
      }),
      {
        onSuccess: () => toast.success('Link defaults saved.'),
        onError: (error) => {
          if (isApiError(error) && error.errors.expiry_days) {
            setProblem(error.errors.expiry_days)
            return
          }
          handleServerError(error)
        },
      }
    )
  }

  return (
    <section className='flex flex-col gap-3' aria-labelledby='defaults-heading'>
      <div>
        <h2 id='defaults-heading' className='text-lg font-semibold'>
          Link defaults
        </h2>
        <p className='text-sm text-muted-foreground'>
          What a new link in {organization.name} starts with. People can still
          change the expiry and mobile-only setting on each link.
        </p>
      </div>
      <form
        onSubmit={submit}
        noValidate
        className='flex max-w-2xl flex-col gap-4'
      >
        <div className='grid gap-2'>
          <Label htmlFor='default-expiry'>Default expiry in days</Label>
          <Input
            id='default-expiry'
            inputMode='numeric'
            className='w-40'
            value={days}
            onChange={(event) => setDays(event.target.value)}
            aria-invalid={problem !== null}
            aria-describedby='default-expiry-hint'
          />
          <p
            id='default-expiry-hint'
            className={
              problem
                ? 'text-sm text-destructive'
                : 'text-sm text-muted-foreground'
            }
          >
            {problem ??
              'Leave empty for links that never expire. Otherwise 1 to 3650 days.'}
          </p>
        </div>
        <div className='flex flex-row items-center justify-between gap-4 rounded-lg border p-3'>
          <div className='space-y-0.5'>
            <Label htmlFor='default-mobile-only'>Mobile only</Label>
            <p className='text-sm text-muted-foreground'>
              New links redirect phones and tablets only. Other devices see a QR
              code.
            </p>
          </div>
          <Switch
            id='default-mobile-only'
            checked={mobileOnly}
            onCheckedChange={setMobileOnly}
          />
        </div>
        <div className='flex flex-row items-center justify-between gap-4 rounded-lg border p-3'>
          <div className='space-y-0.5'>
            <Label htmlFor='default-member-slugs'>
              Members may choose custom slugs
            </Label>
            <p className='text-sm text-muted-foreground'>
              When off, only admins and owners choose a slug. Members get a
              generated one.
            </p>
          </div>
          <Switch
            id='default-member-slugs'
            checked={memberSlugs}
            onCheckedChange={setMemberSlugs}
          />
        </div>
        <div>
          <Button type='submit' disabled={save.isPending}>
            Save
          </Button>
        </div>
      </form>
    </section>
  )
}
