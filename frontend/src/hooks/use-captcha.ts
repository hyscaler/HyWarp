import { useCallback, useEffect, useRef, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { captchaApi, captchaError } from '@/api/captcha'
import { type CaptchaWidget, loadCaptcha, mountCaptcha } from '@/lib/captcha'

export const CAPTCHA_MISSING = 'Complete the challenge to continue.'
export const CAPTCHA_FAILED = 'The challenge did not complete. Try it again.'
export const CAPTCHA_BLOCKED =
  'The challenge did not load. Allow it in your content blocker, then reload the page.'

/** Whether the server wants a challenge on its public forms. */
export function useCaptchaStatus(enabled = true) {
  return useQuery({
    queryKey: ['auth', 'captcha'],
    queryFn: ({ signal }) => captchaApi.status(signal),
    staleTime: Infinity,
    enabled,
  })
}

type Phase = 'loading' | 'ready' | 'failed' | 'blocked'

/** What a form asks its challenge before it submits. */
export type CaptchaTake = { ok: true; captcha_token?: string } | { ok: false }

export interface CaptchaState {
  /** Whether the form shows a challenge at all. */
  shown: boolean
  /** Where the challenge goes. */
  attach: (element: HTMLElement | null) => void
  loading: boolean
  /** What to tell the person, if anything. */
  message: string | null
  /** The token to send, or a message on the page when there is none yet. */
  take(): CaptchaTake
  /** After the server answered: a fresh challenge, and what it said of this one. */
  settle(error?: unknown): void
}

/**
 * The challenge of a public form. `when` says when the form carries it:
 * `always` (sign-up, password reset), or `asked`, only once the server
 * refused the form for want of one (sign-in after failed attempts). Until
 * then nothing is fetched, and the provider's script loads only when the
 * server has a CAPTCHA on.
 */
export function useCaptcha(
  when: 'always' | 'asked',
  theme: 'light' | 'dark'
): CaptchaState {
  const [asked, setAsked] = useState(false)
  const active = when === 'always' || asked
  const { data } = useCaptchaStatus(active)
  const config = active && data?.enabled ? data : undefined
  const provider = config?.provider
  const siteKey = config?.site_key
  const [element, setElement] = useState<HTMLElement | null>(null)
  const [token, setToken] = useState<string | null>(null)
  const [phase, setPhase] = useState<Phase>('loading')
  const [note, setNote] = useState<string | null>(null)
  const widget = useRef<CaptchaWidget | null>(null)

  useEffect(() => {
    if (!provider || !siteKey || !element) return
    let live = true
    loadCaptcha(provider).then(
      (script) => {
        if (!live) return
        setToken(null)
        widget.current = mountCaptcha(script, element, {
          siteKey,
          theme,
          onToken: (fresh) => {
            setToken(fresh)
            setNote(null)
            setPhase('ready')
          },
          onExpired: () => setToken(null),
          onError: () => {
            setToken(null)
            setPhase('failed')
          },
        })
        setPhase('ready')
      },
      () => {
        if (live) setPhase('blocked')
      }
    )
    return () => {
      live = false
      widget.current?.remove()
      widget.current = null
    }
  }, [provider, siteKey, element, theme])

  const shown = Boolean(config)

  const take = useCallback((): CaptchaTake => {
    if (!shown) return { ok: true }
    if (token) return { ok: true, captcha_token: token }
    setNote(CAPTCHA_MISSING)
    return { ok: false }
  }, [shown, token])

  const settle = useCallback((error?: unknown) => {
    const refused = captchaError(error)
    widget.current?.reset()
    setToken(null)
    setNote(refused ?? null)
    if (refused) setAsked(true)
  }, [])

  const trouble =
    phase === 'blocked'
      ? CAPTCHA_BLOCKED
      : phase === 'failed'
        ? CAPTCHA_FAILED
        : null

  return {
    shown,
    attach: setElement,
    loading: shown && phase === 'loading',
    message: (shown && trouble) || note,
    take,
    settle,
  }
}
