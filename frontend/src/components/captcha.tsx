import type { CaptchaState } from '@/hooks/use-captcha'

/**
 * The challenge of a public form, from `useCaptcha`. The provider draws the
 * widget in its own frame, which takes keyboard focus in the form's tab
 * order; the messages here are announced as they appear.
 */
export function Captcha({ captcha }: { captcha: CaptchaState }) {
  const { shown, attach, loading, message } = captcha
  if (!shown && !message) return null
  return (
    <div className='grid gap-2'>
      {shown && (
        <div
          ref={attach}
          role='group'
          aria-label='Challenge'
          className='min-h-16 max-w-full overflow-x-auto'
        />
      )}
      {loading && (
        <p role='status' className='text-sm text-muted-foreground'>
          Loading the challenge...
        </p>
      )}
      {message && (
        <p role='alert' className='text-sm text-destructive'>
          {message}
        </p>
      )}
    </div>
  )
}
