import { useEffect, useState } from 'react'
import { getRouteApi, Link } from '@tanstack/react-router'
import { Download, Plus, Tags, Upload } from 'lucide-react'
import { linksApi } from '@/api/links'
import type { ShortLink } from '@/api/types'
import { canChangeAnyLink, canCreateLinks } from '@/lib/permissions'
import { workspaceName } from '@/lib/workspaces'
import { useDebouncedValue } from '@/hooks/use-debounced-value'
import { useLinks } from '@/hooks/use-links'
import { useTags } from '@/hooks/use-tags'
import { useLinkedWorkspace, useWorkspace } from '@/hooks/use-workspace'
import { Button } from '@/components/ui/button'
import { DropdownMenuItem } from '@/components/ui/dropdown-menu'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { PageHeader } from '@/components/layout/page-header'
import { ListToolbar, SearchField } from '@/components/list/list-toolbar'
import { NotFoundError } from '@/features/errors/not-found-error'
import { DeletedLinks } from './components/deleted-links'
import { LinkDeleteDialog } from './components/link-delete-dialog'
import { LinkHistoryDialog } from './components/link-history-dialog'
import { LinkImportDialog } from './components/link-import-dialog'
import { LinkQrDialog } from './components/link-qr-dialog'
import { LinksTable } from './components/links-table'
import { TagsDialog } from './components/tags-dialog'

const route = getRouteApi('/_authenticated/links/')
const PER_PAGE = 20

/** The filter entry that shows every link: a select cannot hold an empty value. */
const ANY_TAG = 'any-tag'

type DialogState =
  | { kind: 'import' }
  | { kind: 'tags' }
  | { kind: 'delete'; link: ShortLink }
  | { kind: 'history'; link: ShortLink }
  | { kind: 'qr'; link: ShortLink }
  | null

export function Links() {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  // The workspace chosen in the sidebar. A link that names one chooses it,
  // then drops the name from the address.
  const workspaces = useWorkspace()
  const workspace = workspaces.current
  const linked = useLinkedWorkspace(search.workspace)
  useEffect(() => {
    if (linked === 'selected') {
      navigate({
        search: (prev) => ({ ...prev, workspace: undefined }),
        replace: true,
      })
    }
  }, [linked, navigate])
  const q = search.q ?? ''
  const page = search.page ?? 1
  const tag = search.tag ?? ''
  const links = useLinks(workspace?.id, q, tag, page, PER_PAGE)
  const tags = useTags(workspace?.id)
  // The filtered tag stays in the list even when it no longer exists.
  const tagNames = new Set((tags.data?.items ?? []).map((t) => t.name))
  if (tag) tagNames.add(tag)
  const [query, setQuery] = useState(q)
  const settled = useDebouncedValue(query).trim()
  // The search runs once typing pauses, and lands in the address so the
  // way back finds it again.
  useEffect(() => {
    if (settled !== q) {
      navigate({
        search: (prev) => ({
          ...prev,
          q: settled || undefined,
          page: undefined,
        }),
        replace: true,
      })
    }
  }, [settled, q, navigate])
  const [dialog, setDialog] = useState<DialogState>(null)
  const close = () => setDialog(null)

  if (linked === 'missing') return <NotFoundError />

  const creates = workspace !== null && canCreateLinks(workspace.role)
  const newLink = creates && (
    <Button asChild>
      <Link to='/links/new'>
        <Plus aria-hidden='true' /> New link
      </Link>
    </Button>
  )

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-5 sm:gap-6'>
        <PageHeader
          title='Links'
          description={
            workspace
              ? `Short links in ${workspaceName(workspace)}. A change applies to the next click.`
              : 'Short links that redirect to any address.'
          }
        />
        {workspaces.isError && (
          <p role='alert' className='text-sm'>
            Your workspaces could not be loaded. Reload the page to try again.
          </p>
        )}
        {workspace && (
          <>
            <ListToolbar
              search={
                <SearchField
                  value={query}
                  onChange={setQuery}
                  label='Search links'
                  placeholder='Search slugs, destinations and titles'
                />
              }
              filters={
                <Select
                  value={tag || ANY_TAG}
                  onValueChange={(next) =>
                    navigate({
                      search: (prev) => ({
                        ...prev,
                        tag: next === ANY_TAG ? undefined : next,
                        page: undefined,
                      }),
                    })
                  }
                >
                  <SelectTrigger
                    className='w-40 pointer-coarse:min-h-11'
                    aria-label='Filter by tag'
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value={ANY_TAG}>All tags</SelectItem>
                    {[...tagNames].map((name) => (
                      <SelectItem key={name} value={name}>
                        {name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              }
              primary={newLink}
              more={
                <>
                  <DropdownMenuItem asChild>
                    <a href={linksApi.exportUrl(workspace.id)} download>
                      <Download aria-hidden='true' /> Export as CSV
                    </a>
                  </DropdownMenuItem>
                  {creates && (
                    <DropdownMenuItem
                      onClick={() => setDialog({ kind: 'import' })}
                    >
                      <Upload aria-hidden='true' /> Import from CSV
                    </DropdownMenuItem>
                  )}
                  {canChangeAnyLink(workspace.role) && (
                    <DropdownMenuItem
                      onClick={() => setDialog({ kind: 'tags' })}
                    >
                      <Tags aria-hidden='true' /> Manage tags
                    </DropdownMenuItem>
                  )}
                </>
              }
            />
            <LinksTable
              page={links.data}
              role={workspace.role}
              searching={q !== '' || tag !== ''}
              isPending={links.isPending}
              isError={links.isError}
              emptyAction={newLink}
              onPageChange={(next) =>
                navigate({ search: (prev) => ({ ...prev, page: next }) })
              }
              onEdit={(link) =>
                navigate({
                  to: '/links/$id/edit',
                  params: { id: String(link.id) },
                })
              }
              onDelete={(link) => setDialog({ kind: 'delete', link })}
              onHistory={(link) => setDialog({ kind: 'history', link })}
              onQr={(link) => setDialog({ kind: 'qr', link })}
              onTag={(name) =>
                navigate({
                  search: (prev) => ({ ...prev, tag: name, page: undefined }),
                })
              }
            />
            <DeletedLinks
              key={workspace.id}
              workspaceId={workspace.id}
              visible={canChangeAnyLink(workspace.role)}
            />
          </>
        )}
      </Main>

      {workspace && dialog?.kind === 'tags' && (
        <TagsDialog workspaceId={workspace.id} onClose={close} />
      )}
      {workspace && dialog?.kind === 'import' && (
        <LinkImportDialog workspaceId={workspace.id} onClose={close} />
      )}
      {dialog?.kind === 'delete' && (
        <LinkDeleteDialog link={dialog.link} onClose={close} />
      )}
      {dialog?.kind === 'history' && (
        <LinkHistoryDialog link={dialog.link} onClose={close} />
      )}
      {dialog?.kind === 'qr' && (
        <LinkQrDialog link={dialog.link} onClose={close} />
      )}
    </>
  )
}
