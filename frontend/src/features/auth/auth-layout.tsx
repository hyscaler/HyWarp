import { APP_NAME } from '@/config/app'
import { Logo } from '@/assets/logo'

type AuthLayoutProps = {
  children: React.ReactNode
}

export function AuthLayout({ children }: AuthLayoutProps) {
  return (
    // At least the screen's height, so a form taller than a phone scrolls
    // instead of losing its top edge.
    <div className='container grid min-h-svh max-w-none items-center justify-center'>
      <div className='mx-auto flex w-full flex-col justify-center space-y-2 py-8 sm:p-8'>
        <div className='mb-4 flex items-center justify-center'>
          <Logo className='me-2' />
          <h1 className='text-xl font-medium'>{APP_NAME}</h1>
        </div>
        {children}
      </div>
    </div>
  )
}
