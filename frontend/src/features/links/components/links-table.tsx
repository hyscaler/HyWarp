import { Link } from '@tanstack/react-router'
import { MoreHorizontal, Smartphone } from 'lucide-react'
import { toast } from 'sonner'
import type { Page, ShortLink, WorkspaceRole } from '@/api/types'
import { formatTimestamp, previewUrl } from '@/lib/format'
import { canChangeLink } from '@/lib/permissions'
import { useCurrentUser } from '@/hooks/use-session'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { ListPager } from '@/components/list/list-pager'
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
import { CopyButton, ShortLinkText } from '@/components/short-link'
import { StatusBadge } from './status-badge'

type Props = {
  page: Page<ShortLink> | undefined
  role: WorkspaceRole
  searching: boolean
  isPending: boolean
  isError: boolean
  onPageChange: (page: number) => void
  onEdit: (link: ShortLink) => void
  onDelete: (link: ShortLink) => void
  onHistory: (link: ShortLink) => void
  onQr: (link: ShortLink) => void
  /** Filters the list by a tag. */
  onTag: (name: string) => void
  /** Where an empty workspace's first link is made; nothing for viewers. */
  emptyAction?: React.ReactNode
}

const COLUMNS = 6

function copy(url: string) {
  navigator.clipboard.writeText(url).then(
    () => toast.success(`Copied ${url}`),
    () => toast.error('Copying is not allowed here. Select the link instead.')
  )
}

/** The destination without its scheme, as it reads best in a list. */
function bare(url: string): string {
  return url.replace(/^https?:\/\//, '')
}

export function LinksTable({
  page,
  role,
  searching,
  isPending,
  isError,
  onPageChange,
  onEdit,
  onDelete,
  onHistory,
  onQr,
  onTag,
  emptyAction,
}: Props) {
  const me = useCurrentUser()

  let body: React.ReactNode
  if (isPending) {
    body = <ListMessage columns={COLUMNS}>Loading links...</ListMessage>
  } else if (isError || !page) {
    body = (
      <ListMessage columns={COLUMNS}>
        The links could not be loaded. Reload the page to try again.
      </ListMessage>
    )
  } else if (page.items.length === 0) {
    body = (
      <ListMessage columns={COLUMNS}>
        {searching ? (
          'No link matches. Clear the search or the tag to see every link.'
        ) : (
          <span className='flex flex-col items-center gap-3'>
            No links in this workspace yet.
            {emptyAction}
          </span>
        )}
      </ListMessage>
    )
  } else {
    body = page.items.map((link) => {
      // A takedown is lifted only by a site admin (ADR 0016).
      const changeable =
        canChangeLink(role, link, me?.id) && link.status !== 'taken_down'
      return (
        <ListRow key={link.id}>
          <ListCell kind='primary' className='md:w-[40%] md:max-w-0'>
            <div className='flex min-w-0 items-center gap-1'>
              <Link
                to='/links/$id/analytics'
                params={{ id: String(link.id) }}
                className='min-w-0 truncate rounded-sm text-[0.9375rem] outline-none hover:underline focus-visible:ring-2 focus-visible:ring-ring'
                aria-label={`${link.short_url}, analytics`}
              >
                <ShortLinkText url={link.short_url} />
              </Link>
              <CopyButton
                text={link.short_url}
                label={`Copy ${link.short_url}`}
              />
            </div>
            {link.title && (
              <div className='truncate text-sm text-foreground'>
                {link.title}
              </div>
            )}
            <a
              href={link.target_url}
              target='_blank'
              rel='noopener noreferrer'
              className='block truncate text-xs text-muted-foreground hover:text-foreground hover:underline'
              title={link.target_url}
            >
              {bare(link.target_url)}
              <span className='sr-only'> (opens in a new tab)</span>
            </a>
            {link.takedown && (
              <div className='mt-1 text-xs wrap-anywhere whitespace-normal text-destructive'>
                Disabled by a site admin on{' '}
                {formatTimestamp(link.takedown.taken_down_at)}
                {link.takedown.reason && `: ${link.takedown.reason}`}. It
                answers 410 Gone.
              </div>
            )}
          </ListCell>
          <ListCell label='Status'>
            <div className='flex flex-wrap items-center gap-1'>
              <StatusBadge status={link.status} />
              {link.mobile_only && (
                <Badge
                  variant='outline'
                  title='Phones and tablets are redirected. Other devices see a QR code.'
                >
                  <Smartphone aria-hidden='true' />
                  Mobile only
                </Badge>
              )}
            </div>
            {link.expires_at !== null && (
              <div className='mt-0.5 text-xs text-muted-foreground'>
                {link.status === 'expired' ? 'Expired ' : 'Expires '}
                <RelativeTime seconds={link.expires_at} />
              </div>
            )}
          </ListCell>
          <ListCell label='Tags'>
            {link.tags.length > 0 ? (
              <div className='flex max-w-56 flex-wrap gap-1'>
                {link.tags.map((name) => (
                  <Badge
                    key={name}
                    variant='secondary'
                    className='font-normal pointer-coarse:min-h-8'
                    asChild
                  >
                    <button
                      type='button'
                      title={`Show only links tagged ${name}`}
                      onClick={() => onTag(name)}
                    >
                      {name}
                    </button>
                  </Badge>
                ))}
              </div>
            ) : (
              <span className='text-muted-foreground'>None</span>
            )}
          </ListCell>
          <ListCell label='Clicks' className='tabular-nums md:text-end'>
            {link.clicks.toLocaleString()}
          </ListCell>
          <ListCell label='Created' className='whitespace-nowrap'>
            <RelativeTime seconds={link.created_at} />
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
                  <span className='sr-only'>Actions for {link.slug}</span>
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align='end'>
                <DropdownMenuItem asChild>
                  <Link
                    to='/links/$id/analytics'
                    params={{ id: String(link.id) }}
                  >
                    Analytics
                  </Link>
                </DropdownMenuItem>
                <DropdownMenuItem
                  disabled={!changeable}
                  onClick={() => onEdit(link)}
                >
                  Edit
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => onQr(link)}>
                  QR code
                </DropdownMenuItem>
                <DropdownMenuItem
                  onClick={() => copy(previewUrl(link.short_url))}
                >
                  Copy preview link
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => onHistory(link)}>
                  History
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuItem
                  variant='destructive'
                  disabled={!changeable}
                  onClick={() => onDelete(link)}
                >
                  Delete
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </ListCell>
        </ListRow>
      )
    })
  }

  return (
    <div className='flex flex-col gap-3'>
      <ListTable caption='Links'>
        <ListHeader>
          <ListHead>Short link</ListHead>
          <ListHead>Status</ListHead>
          <ListHead>Tags</ListHead>
          <ListHead className='text-end'>Clicks</ListHead>
          <ListHead>Created</ListHead>
          <ListHead>
            <span className='sr-only'>Actions</span>
          </ListHead>
        </ListHeader>
        <ListBody>{body}</ListBody>
      </ListTable>
      {page && (
        <ListPager
          label='Links'
          noun={['link', 'links']}
          page={page.page}
          total={page.total}
          perPage={page.per_page}
          onPage={onPageChange}
        />
      )}
    </div>
  )
}
