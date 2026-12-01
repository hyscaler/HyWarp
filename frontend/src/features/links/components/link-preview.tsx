import { useState } from 'react'
import { Clock, Globe, Pause, QrCode, Smartphone, Tag } from 'lucide-react'
import { linksApi } from '@/api/links'
import type { ShortLink } from '@/api/types'
import { formatTimestamp, fromLocalInput } from '@/lib/format'
import { destinationHost } from '@/lib/link-wizard'
import type { LinkValues } from '@/lib/validation'
import { WarpField } from '@/components/brand/warp'

/**
 * The link as the form has it now, beside the steps: its short address,
 * where it goes and how it behaves, and its QR code once it exists. It
 * follows the fields as they are typed and is read out by none of them:
 * the review step says the same in words.
 */
export function LinkPreview({
  values,
  base,
  link,
}: {
  values: LinkValues
  /** Where short links start; `null` while unknown. */
  base: string | null
  /** The saved link, when editing one: its QR code can be shown. */
  link?: ShortLink
}) {
  const [qrFailed, setQrFailed] = useState(false)
  const host = base?.replace(/^https?:\/\//, '') ?? ''
  const slug = values.slug.trim()
  const target = destinationHost(values.target_url)
  const expires = fromLocalInput(values.expires_at)
  const slugChanged = link !== undefined && slug !== '' && slug !== link.slug

  return (
    <aside
      aria-label='Preview'
      className='dark relative isolate overflow-hidden rounded-2xl bg-background p-5 text-foreground sm:p-6'
    >
      <WarpField />
      <p className='text-xs text-muted-foreground'>Preview</p>
      <p className='mt-2 text-xl font-semibold tracking-tight wrap-anywhere'>
        <span className='text-muted-foreground'>{host}/</span>
        {slug ? (
          <span className='text-primary'>{slug}</span>
        ) : (
          <span className='text-muted-foreground italic'>generated</span>
        )}
      </p>
      {values.title.trim() && (
        <p className='mt-1 text-sm wrap-anywhere'>{values.title.trim()}</p>
      )}
      <ul className='mt-4 grid gap-2 text-sm'>
        <li className='flex items-start gap-2'>
          <Globe aria-hidden='true' className='mt-0.5 size-4 shrink-0' />
          <span className='min-w-0 wrap-anywhere text-muted-foreground'>
            {target ? `Goes to ${target}` : 'No destination yet'}
          </span>
        </li>
        {values.tags.length > 0 && (
          <li className='flex items-start gap-2'>
            <Tag aria-hidden='true' className='mt-0.5 size-4 shrink-0' />
            <span className='min-w-0 wrap-anywhere text-muted-foreground'>
              {values.tags.join(', ')}
            </span>
          </li>
        )}
        {expires !== null && (
          <li className='flex items-start gap-2'>
            <Clock aria-hidden='true' className='mt-0.5 size-4 shrink-0' />
            <span className='text-muted-foreground'>
              Stops on {formatTimestamp(expires)}
            </span>
          </li>
        )}
        {values.mobile_only && (
          <li className='flex items-start gap-2'>
            <Smartphone aria-hidden='true' className='mt-0.5 size-4 shrink-0' />
            <span className='text-muted-foreground'>
              Phones and tablets only; others see its QR code
            </span>
          </li>
        )}
        {values.disabled && (
          <li className='flex items-start gap-2'>
            <Pause aria-hidden='true' className='mt-0.5 size-4 shrink-0' />
            <span className='text-muted-foreground'>
              Disabled: answers 410 Gone
            </span>
          </li>
        )}
      </ul>
      <div className='mt-5 flex items-center gap-4'>
        {link && !qrFailed ? (
          <img
            src={linksApi.qrUrl(link.id, link.updated_at)}
            alt={`QR code of ${link.short_url}`}
            width={112}
            height={112}
            className='size-28 shrink-0 rounded-md bg-white p-1'
            onError={() => setQrFailed(true)}
          />
        ) : (
          <span
            aria-hidden='true'
            className='flex size-28 shrink-0 items-center justify-center rounded-md border border-dashed text-muted-foreground'
          >
            <QrCode className='size-8' />
          </span>
        )}
        <p className='text-xs text-muted-foreground'>
          {link
            ? slugChanged
              ? 'The QR code of the saved slug. Saving draws a new one, and printed codes of the old slug stop working.'
              : 'Its QR code, to download from the list of links.'
            : 'The QR code is drawn when the link is created.'}
        </p>
      </div>
    </aside>
  )
}
