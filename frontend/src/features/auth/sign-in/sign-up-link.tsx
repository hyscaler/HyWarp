import { Link } from '@tanstack/react-router'

export function SignUpLink() {
  return (
    <p className='mt-4 text-center text-sm text-muted-foreground'>
      New here?{' '}
      <Link to='/sign-up' className='underline'>
        Create an account
      </Link>
    </p>
  )
}
