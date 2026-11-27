import { Search } from '@/components/search'
import { ThemeSwitch } from '@/components/theme-switch'
import { Header } from './header'

/** The header used by every signed-in page. */
export function AppHeader({ fixed }: { fixed?: boolean }) {
  return (
    <Header fixed={fixed}>
      <Search className='me-auto' />
      <ThemeSwitch />
    </Header>
  )
}
