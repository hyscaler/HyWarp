import { useEffect, useRef, useState } from 'react'
import { Link } from '@tanstack/react-router'
import { Plus } from 'lucide-react'
import { toast } from 'sonner'
import { linksApi } from '@/api/links'
import { savePng, saveSvg } from '@/lib/qr'
import { useLink } from '@/hooks/use-links'
import { Button } from '@/components/ui/button'
import { WarpField } from '@/components/brand/warp'
import { CopyButton, ShortLinkText } from '@/components/short-link'
import { LinkPage } from './components/link-page'

/** What follows creating a link: its short address to copy, and its QR code. */
export function LinkCreated({ id }: { id: number }) {
  const link = useLink(id)
  const heading = useRef<HTMLHeadingElement>(null)
  const [qrFailed, setQrFailed] = useState(false)
  const made = link.data

  useEffect(() => {
    if (made) heading.current?.focus()
  }, [made])

  const qr = made ? linksApi.qrUrl(made.id, made.updated_at) : ''

  return (
    <LinkPage wide title='New link' workspaceId={made?.workspace_id}>
      {link.isPending && (
        <p className='text-sm text-muted-foreground'>Loading the link...</p>
      )}
      {link.isError && (
        <p role='alert' className='text-sm'>
          This link could not be loaded. Find it in the list of links.
        </p>
      )}
      {made && (
        <div className='grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(18rem,24rem)]'>
          <section className='dark relative isolate overflow-hidden rounded-2xl bg-background p-6 text-foreground sm:p-8'>
            <WarpField />
            <h2
              ref={heading}
              tabIndex={-1}
              className='text-sm text-muted-foreground outline-none'
            >
              Your link is ready
            </h2>
            <p className='mt-3 text-2xl font-semibold tracking-tight sm:text-4xl'>
              <ShortLinkText url={made.short_url} />
            </p>
            <p className='mt-3 text-sm text-muted-foreground'>
              {made.status === 'disabled'
                ? 'It is disabled: it answers 410 Gone until you enable it.'
                : made.mobile_only
                  ? 'Phones and tablets are redirected. Other devices see its QR code.'
                  : 'It redirects from now on.'}
            </p>
            <p className='mt-1 text-sm wrap-anywhere text-muted-foreground'>
              Goes to {made.target_url}
            </p>
            <div className='mt-6 flex flex-wrap gap-3'>
              <CopyButton
                text={made.short_url}
                label={`Copy ${made.short_url}`}
                variant='default'
              >
                Copy the short link
              </CopyButton>
              <Button variant='outline' asChild>
                <Link to='/links/new' search={{ workspace: made.workspace_id }}>
                  <Plus aria-hidden='true' /> Create another
                </Link>
              </Button>
              <Button variant='ghost' asChild>
                <Link to='/links' search={{ workspace: made.workspace_id }}>
                  All links
                </Link>
              </Button>
            </div>
          </section>
          <section
            aria-labelledby='qr-heading'
            className='flex flex-col items-center gap-4 rounded-2xl border bg-card p-6'
          >
            <h2 id='qr-heading' className='self-start font-semibold'>
              QR code
            </h2>
            {qrFailed ? (
              <p className='text-sm'>The QR code could not be loaded.</p>
            ) : (
              <img
                src={qr}
                alt={`QR code of ${made.short_url}`}
                width={256}
                height={256}
                className='aspect-square w-full max-w-60 rounded-lg border bg-white p-2'
                onError={() => setQrFailed(true)}
              />
            )}
            <div className='flex flex-wrap justify-center gap-2'>
              <Button
                variant='outline'
                size='sm'
                disabled={qrFailed}
                onClick={() => saveSvg(qr, made.slug)}
              >
                Download SVG
              </Button>
              <Button
                variant='outline'
                size='sm'
                disabled={qrFailed}
                onClick={() =>
                  savePng(qr, made.slug).catch(() =>
                    toast.error('The PNG could not be made. Download the SVG.')
                  )
                }
              >
                Download PNG
              </Button>
            </div>
          </section>
        </div>
      )}
    </LinkPage>
  )
}
