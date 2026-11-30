import { useEffect, useRef, useState } from 'react'
import { Link } from '@tanstack/react-router'
import { Copy, Plus } from 'lucide-react'
import { toast } from 'sonner'
import { linksApi } from '@/api/links'
import { useLink } from '@/hooks/use-links'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
} from '@/components/ui/card'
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

  function copy(url: string) {
    navigator.clipboard.writeText(url).then(
      () => toast.success(`Copied ${url}`),
      () => toast.error('Copying is not allowed here. Select the link instead.')
    )
  }

  return (
    <LinkPage title='New link' workspaceId={made?.workspace_id}>
      {link.isPending && (
        <p className='text-sm text-muted-foreground'>Loading the link...</p>
      )}
      {link.isError && (
        <p role='alert' className='text-sm'>
          This link could not be loaded. Find it in the list of links.
        </p>
      )}
      {made && (
        <Card>
          <CardHeader>
            <h2
              ref={heading}
              tabIndex={-1}
              className='text-lg leading-none font-semibold outline-none'
            >
              Your link is ready
            </h2>
            <CardDescription>
              {made.status === 'disabled'
                ? 'It is disabled: it answers 410 Gone until you enable it.'
                : made.mobile_only
                  ? 'Phones and tablets are redirected. Other devices see the QR code below.'
                  : 'It redirects from now on.'}
            </CardDescription>
          </CardHeader>
          <CardContent className='space-y-4'>
            <div className='flex flex-wrap items-center gap-2'>
              <p className='min-w-0 flex-1 rounded-md border bg-muted/40 px-3 py-2 font-mono text-sm wrap-anywhere select-all'>
                {made.short_url}
              </p>
              <Button type='button' onClick={() => copy(made.short_url)}>
                <Copy aria-hidden='true' /> Copy
              </Button>
            </div>
            {qrFailed ? (
              <p className='text-sm'>The QR code could not be loaded.</p>
            ) : (
              <img
                src={linksApi.qrUrl(made.id, made.updated_at)}
                alt={`QR code of ${made.short_url}`}
                width={256}
                height={256}
                className='aspect-square w-full max-w-56 rounded border bg-white'
                onError={() => setQrFailed(true)}
              />
            )}
          </CardContent>
          <CardFooter className='mt-6 flex-wrap justify-between gap-2'>
            <Button variant='outline' asChild>
              <Link to='/links' search={{ workspace: made.workspace_id }}>
                Back to all links
              </Link>
            </Button>
            <Button variant='outline' asChild>
              <Link to='/links/new' search={{ workspace: made.workspace_id }}>
                <Plus aria-hidden='true' /> Create another
              </Link>
            </Button>
          </CardFooter>
        </Card>
      )}
    </LinkPage>
  )
}
