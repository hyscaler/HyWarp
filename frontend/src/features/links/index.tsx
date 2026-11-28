import { useState } from 'react'
import { getRouteApi, Link } from '@tanstack/react-router'
import { Download, Plus, Search, Settings, Upload } from 'lucide-react'
import { linksApi } from '@/api/links'
import type { ShortLink } from '@/api/types'
import { canChangeAnyLink, canCreateLinks } from '@/lib/permissions'
import { useLinks, useWorkspaces } from '@/hooks/use-links'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'
import { OrganizationDialog } from '@/features/organizations/components/organization-dialog'
import { DeletedLinks } from './components/deleted-links'
import { LinkDeleteDialog } from './components/link-delete-dialog'
import { LinkDialog } from './components/link-dialog'
import { LinkHistoryDialog } from './components/link-history-dialog'
import { LinkImportDialog } from './components/link-import-dialog'
import { LinkQrDialog } from './components/link-qr-dialog'
import { LinkStatsDialog } from './components/link-stats-dialog'
import { LinksTable } from './components/links-table'
import { WorkspaceSelect } from './components/workspace-select'

const route = getRouteApi('/_authenticated/links/')
const PER_PAGE = 20

type DialogState =
  | { kind: 'create' }
  | { kind: 'import' }
  | { kind: 'organization' }
  | { kind: 'edit'; link: ShortLink }
  | { kind: 'delete'; link: ShortLink }
  | { kind: 'history'; link: ShortLink }
  | { kind: 'stats'; link: ShortLink }
  | { kind: 'qr'; link: ShortLink }
  | null

export function Links() {
  const search = route.useSearch()
  const navigate = route.useNavigate()
  const workspaces = useWorkspaces()
  const items = workspaces.data?.items ?? []
  // The workspace asked for, or the personal one.
  const workspace =
    items.find((w) => w.id === search.workspace) ?? items[0] ?? null
  const q = search.q ?? ''
  const page = search.page ?? 1
  const links = useLinks(workspace?.id, q, page, PER_PAGE)
  const [query, setQuery] = useState(q)
  const [dialog, setDialog] = useState<DialogState>(null)
  const close = () => setDialog(null)

  return (
    <>
      <AppHeader fixed />
      <Main className='flex flex-1 flex-col gap-4 sm:gap-6'>
        <div className='flex flex-wrap items-end justify-between gap-2'>
          <div>
            <h2 className='text-2xl font-bold tracking-tight'>Links</h2>
            <p className='text-muted-foreground'>
              Short links that redirect to any address. Changes apply at once.
            </p>
          </div>
          <div className='flex flex-wrap items-center gap-2'>
            {workspace && (
              <WorkspaceSelect
                workspaces={items}
                value={workspace.id}
                onChange={(id) => {
                  setQuery('')
                  navigate({ search: { workspace: id } })
                }}
                onCreate={() => setDialog({ kind: 'organization' })}
              />
            )}
            {workspace?.kind === 'organization' && (
              <Button asChild variant='outline'>
                <Link
                  to='/organizations/$id'
                  params={{ id: String(workspace.id) }}
                >
                  <Settings /> Organization
                </Link>
              </Button>
            )}
            {workspace && (
              <Button asChild variant='outline'>
                <a href={linksApi.exportUrl(workspace.id)} download>
                  <Download /> Export
                </a>
              </Button>
            )}
            {workspace && canCreateLinks(workspace.role) && (
              <Button
                variant='outline'
                onClick={() => setDialog({ kind: 'import' })}
              >
                <Upload /> Import
              </Button>
            )}
            {workspace && canCreateLinks(workspace.role) && (
              <Button onClick={() => setDialog({ kind: 'create' })}>
                <Plus /> New link
              </Button>
            )}
          </div>
        </div>
        {workspaces.isError && (
          <p className='text-sm'>Your workspaces could not be loaded.</p>
        )}
        {workspace && (
          <>
            <form
              className='flex max-w-md gap-2'
              role='search'
              onSubmit={(event) => {
                event.preventDefault()
                navigate({
                  search: (prev) => ({
                    ...prev,
                    q: query.trim() || undefined,
                    page: undefined,
                  }),
                })
              }}
            >
              <Input
                type='search'
                placeholder='Search slugs, destinations and titles'
                aria-label='Search links'
                value={query}
                onChange={(event) => setQuery(event.target.value)}
              />
              <Button type='submit' variant='outline'>
                <Search /> Search
              </Button>
            </form>
            <LinksTable
              page={links.data}
              role={workspace.role}
              searching={q !== ''}
              isPending={links.isPending}
              isError={links.isError}
              onPageChange={(next) =>
                navigate({ search: (prev) => ({ ...prev, page: next }) })
              }
              onEdit={(link) => setDialog({ kind: 'edit', link })}
              onDelete={(link) => setDialog({ kind: 'delete', link })}
              onHistory={(link) => setDialog({ kind: 'history', link })}
              onStats={(link) => setDialog({ kind: 'stats', link })}
              onQr={(link) => setDialog({ kind: 'qr', link })}
            />
            <DeletedLinks
              key={workspace.id}
              workspaceId={workspace.id}
              visible={canChangeAnyLink(workspace.role)}
            />
          </>
        )}
      </Main>

      {dialog?.kind === 'organization' && (
        <OrganizationDialog onClose={close} />
      )}
      {workspace && dialog?.kind === 'create' && (
        <LinkDialog workspaceId={workspace.id} onClose={close} />
      )}
      {workspace && dialog?.kind === 'import' && (
        <LinkImportDialog workspaceId={workspace.id} onClose={close} />
      )}
      {workspace && dialog?.kind === 'edit' && (
        <LinkDialog
          workspaceId={workspace.id}
          link={dialog.link}
          onClose={close}
        />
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
      {dialog?.kind === 'stats' && (
        <LinkStatsDialog link={dialog.link} onClose={close} />
      )}
    </>
  )
}
