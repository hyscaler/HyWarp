import { StrictMode } from 'react'
import ReactDOM from 'react-dom/client'
import { QueryClientProvider } from '@tanstack/react-query'
import { RouterProvider, createRouter } from '@tanstack/react-router'
import { APP_NAME } from '@/config/app'
import { isPublicPath } from '@/lib/paths'
import { clearSession } from '@/lib/queries'
import {
  createQueryClient,
  createUnauthorizedHandler,
} from '@/lib/query-client'
import { ThemeProvider } from './context/theme-provider'
import { routeTree } from './routeTree.gen'
import './styles/index.css'

const queryClient = createQueryClient({
  onUnauthorized: createUnauthorizedHandler({
    getLocation: () => router.state.location,
    isPublicPath,
    clear: () => clearSession(queryClient),
    goToSignIn: (redirect) =>
      router.navigate({ to: '/sign-in', search: { redirect }, replace: true }),
  }),
})

const router = createRouter({
  routeTree,
  context: { queryClient },
  defaultPreload: 'intent',
  defaultPreloadStaleTime: 0,
  scrollRestoration: true,
})

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router
  }
}

document.title = APP_NAME

const rootElement = document.getElementById('root')!
ReactDOM.createRoot(rootElement).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <ThemeProvider>
        <RouterProvider router={router} />
      </ThemeProvider>
    </QueryClientProvider>
  </StrictMode>
)
