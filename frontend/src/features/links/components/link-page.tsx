import { Link } from '@tanstack/react-router'
import { ArrowLeft } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { AppHeader } from '@/components/layout/app-header'
import { Main } from '@/components/layout/main'

type Props = {
  title: string
  description?: string
  /** The workspace whose list the way back leads to. */
  workspaceId?: number
  children: React.ReactNode
}

/** A full page about one link, inside the dashboard, with the way back to the list. */
export function LinkPage({ title, description, workspaceId, children }: Props) {
  return (
    <>
      <AppHeader fixed />
      <Main>
        <div className='mx-auto flex w-full max-w-2xl flex-col gap-6'>
          <div>
            <Button variant='link' asChild className='h-auto p-0'>
              <Link to='/links' search={{ workspace: workspaceId }}>
                <ArrowLeft aria-hidden='true' /> All links
              </Link>
            </Button>
            <h1 className='mt-2 text-2xl font-bold tracking-tight'>{title}</h1>
            {description && (
              <p className='text-muted-foreground'>{description}</p>
            )}
          </div>
          {children}
        </div>
      </Main>
    </>
  )
}
