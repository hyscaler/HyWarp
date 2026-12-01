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
    <section className='flex flex-col gap-4' aria-labelledby='defaults-heading'>
      <div className='max-w-2xl'>
        <h2 id='defaults-heading' className='text-base font-semibold'>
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
        className='max-w-2xl divide-y rounded-xl border bg-card'
      >
        <div className='grid gap-2 p-4 sm:grid-cols-[minmax(0,1fr)_10rem] sm:items-start sm:gap-6 sm:p-5'>
          <div className='space-y-0.5'>
            <Label htmlFor='default-expiry'>Expiry</Label>
            <p
              id='default-expiry-hint'
              className={
                problem
                  ? 'text-sm text-destructive'
                  : 'text-sm text-muted-foreground'
              }
            >
              {problem ??
                'Days after which a new link stops working. Leave empty for links that never expire, or 1 to 3650.'}
            </p>
          </div>
          <div className='relative'>
            <Input
              id='default-expiry'
              inputMode='numeric'
              placeholder='Never'
              className='pe-12'
              value={days}
              onChange={(event) => setDays(event.target.value)}
              aria-invalid={problem !== null}
              aria-describedby='default-expiry-hint'
            />
            <span
              aria-hidden='true'
              className='pointer-events-none absolute end-3 top-1/2 -translate-y-1/2 text-sm text-muted-foreground'
            >
              days
            </span>
          </div>
        </div>
        <div className='flex items-center justify-between gap-6 p-4 sm:p-5'>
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
        <div className='flex items-center justify-between gap-6 p-4 sm:p-5'>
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
        <div className='flex justify-end bg-muted/40 p-3 sm:px-5'>
          <Button type='submit' disabled={save.isPending}>
            Save defaults
          </Button>
        </div>
      </form>
    </section>
  )
}
