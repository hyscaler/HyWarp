import { Link } from '@tanstack/react-router'
import {
  ChevronLeft,
  ChevronRight,
  Copy,
  ExternalLink,
  MoreHorizontal,
  Smartphone,
} from 'lucide-react'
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
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'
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
}

const COLUMNS = 8

function copy(link: ShortLink, url: string = link.short_url) {
  navigator.clipboard.writeText(url).then(
    () => toast.success(`Copied ${url}`),
    () => toast.error('Copying is not allowed here. Select the link instead.')
  )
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
}: Props) {
  const me = useCurrentUser()
  const totalPages = page
    ? Math.max(1, Math.ceil(page.total / page.per_page))
    : 1

  let body: React.ReactNode
  if (isPending) {
    body = <MessageRow>Loading links...</MessageRow>
  } else if (isError || !page) {
    body = <MessageRow>The links could not be loaded.</MessageRow>
  } else if (page.items.length === 0) {
    body = (
      <MessageRow>
        {searching
          ? 'No link matches your search.'
          : 'No links yet. Create the first one.'}
      </MessageRow>
    )
  } else {
    body = page.items.map((link) => {
      // A takedown is lifted only by a site admin (ADR 0016).
      const changeable =
        canChangeLink(role, link, me?.id) && link.status !== 'taken_down'
      return (
        <TableRow key={link.id}>
          <TableCell className='max-w-72 whitespace-normal'>
            <div className='flex items-center gap-1'>
              <span className='font-mono font-medium'>{link.slug}</span>
              <Button
                variant='ghost'
                size='icon'
                className='size-7'
                onClick={() => copy(link)}
              >
                <Copy />
                <span className='sr-only'>Copy {link.short_url}</span>
              </Button>
            </div>
            {link.title && (
              <div className='text-xs text-muted-foreground'>{link.title}</div>
            )}
            {link.mobile_only && (
              <Badge
                variant='outline'
                className='mt-1'
                title='Phones and tablets are redirected. Other devices see a QR code.'
              >
                <Smartphone aria-hidden='true' />
                Mobile only
              </Badge>
            )}
            {link.takedown && (
              <div className='text-xs wrap-anywhere text-destructive'>
                Disabled by a site admin on{' '}
                {formatTimestamp(link.takedown.taken_down_at)}
                {link.takedown.reason && `: ${link.takedown.reason}`}. It
                answers 410 Gone.
              </div>
            )}
          </TableCell>
          <TableCell className='max-w-80'>
            <a
              href={link.target_url}
              target='_blank'
              rel='noopener noreferrer'
              className='flex max-w-80 items-center gap-1 truncate text-sm hover:underline'
              title={link.target_url}
            >
              <span className='truncate'>{link.target_url}</span>
              <ExternalLink className='size-3 shrink-0' />
            </a>
          </TableCell>
          <TableCell>
            <div className='flex max-w-48 flex-wrap gap-1'>
              {link.tags.map((name) => (
                <Badge key={name} variant='outline' className='py-1' asChild>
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
          </TableCell>
          <TableCell>
            <StatusBadge status={link.status} />
            {link.expires_at !== null && (
              <div className='text-xs text-nowrap text-muted-foreground'>
                {link.status === 'expired' ? 'Expired ' : 'Expires '}
                {formatTimestamp(link.expires_at)}
              </div>
            )}
          </TableCell>
          <TableCell className='text-end tabular-nums'>
            {link.clicks.toLocaleString()}
          </TableCell>
          <TableCell className='text-nowrap'>
            {formatTimestamp(link.created_at)}
          </TableCell>
          <TableCell className='text-nowrap'>
            {formatTimestamp(link.updated_at)}
          </TableCell>
          <TableCell className='sticky-end text-end'>
            <DropdownMenu modal={false}>
              <DropdownMenuTrigger asChild>
                <Button variant='ghost' size='icon' className='size-8'>
                  <MoreHorizontal />
                  <span className='sr-only'>Actions for {link.slug}</span>
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align='end'>
                <DropdownMenuItem onClick={() => copy(link)}>
                  Copy short link
                </DropdownMenuItem>
                <DropdownMenuItem
                  onClick={() => copy(link, previewUrl(link.short_url))}
                >
                  Copy preview link
                </DropdownMenuItem>
                <DropdownMenuItem
                  disabled={!changeable}
                  onClick={() => onEdit(link)}
                >
                  Edit
                </DropdownMenuItem>
                <DropdownMenuItem asChild>
                  <Link
                    to='/links/$id/analytics'
                    params={{ id: String(link.id) }}
                  >
                    Analytics
                  </Link>
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => onQr(link)}>
                  QR code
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
          </TableCell>
        </TableRow>
      )
    })
  }

  return (
    <div className='flex flex-1 flex-col gap-4'>
      <div className='overflow-x-auto rounded-md border'>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Short link</TableHead>
              <TableHead>Destination</TableHead>
              <TableHead>Tags</TableHead>
              <TableHead>Status</TableHead>
              <TableHead className='text-end'>Clicks</TableHead>
              <TableHead>Created</TableHead>
              <TableHead>Changed</TableHead>
              <TableHead className='sticky-end'>
                <span className='sr-only'>Actions</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>{body}</TableBody>
        </Table>
      </div>
      {page && page.total > 0 && (
        <div className='flex items-center justify-between text-sm'>
          <span className='text-muted-foreground'>
            {page.total} {page.total === 1 ? 'link' : 'links'}
          </span>
          <div className='flex items-center gap-2'>
            <span>
              Page {page.page} of {totalPages}
            </span>
            <Button
              variant='outline'
              size='icon'
              className='size-8'
              disabled={page.page <= 1}
              onClick={() => onPageChange(page.page - 1)}
            >
              <ChevronLeft />
              <span className='sr-only'>Previous page</span>
            </Button>
            <Button
              variant='outline'
              size='icon'
              className='size-8'
              disabled={page.page >= totalPages}
              onClick={() => onPageChange(page.page + 1)}
            >
              <ChevronRight />
              <span className='sr-only'>Next page</span>
            </Button>
          </div>
        </div>
      )}
    </div>
  )
}

function MessageRow({ children }: { children: React.ReactNode }) {
  return (
    <TableRow>
      <TableCell colSpan={COLUMNS} className='h-24 text-center'>
        {children}
      </TableCell>
    </TableRow>
  )
}
