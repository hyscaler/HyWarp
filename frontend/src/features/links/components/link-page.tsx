import { Link } from '@tanstack/react-router'
import { ArrowLeft } from 'lucide-react'
import { cn } from '@/lib/utils'
import { Button } from '@/components/ui/button'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'

type Props = {
  title: string
  description?: string
  /** The workspace whose list the way back leads to. */
  workspaceId?: number
  /** For a page of charts and tables, which needs the width a form does not. */
  wide?: boolean
  children: React.ReactNode
}

/** A full page about one link, inside the dashboard, with the way back to the list. */
export function LinkPage({
  title,
  description,
  workspaceId,
  wide = false,
  children,
}: Props) {
  return (
    <>
      <AppHeader fixed />
      <Main>
        <div
          className={cn(
            'mx-auto flex w-full flex-col gap-6',
            wide ? 'max-w-6xl' : 'max-w-2xl'
          )}
        >
          <div>
            <Button variant='link' asChild className='h-auto p-0'>
              <Link to='/links' search={{ workspace: workspaceId }}>
                <ArrowLeft aria-hidden='true' /> All links
              </Link>
            </Button>
            <h1 className='mt-2 text-2xl font-semibold tracking-tight sm:text-3xl'>
              {title}
            </h1>
            {description && (
              <p className='break-all text-muted-foreground'>{description}</p>
            )}
          </div>
          {children}
        </div>
      </Main>
    </>
  )
}
