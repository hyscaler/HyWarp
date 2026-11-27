import { Link } from '@tanstack/react-router'

export function ForgotLink() {
  return (
    <p className='mt-2 text-center text-sm'>
      <Link to='/forgot-password' className='text-muted-foreground underline'>
        Forgot your password?
      </Link>
    </p>
  )
}
