import type { CaptchaProvider } from '@/api/captcha'

/** What a provider's script puts on `window`, as far as it is used here. */
export interface CaptchaScript {
  render(element: HTMLElement, options: Record<string, unknown>): unknown
  reset(id: unknown): void
  /** reCAPTCHA has none. */
  remove?(id: unknown): void
}

/** A challenge shown on the page. */
export interface CaptchaWidget {
  /** A fresh challenge: a token passes once. */
  reset(): void
  remove(): void
}

export interface CaptchaOptions {
  siteKey: string
  theme: 'light' | 'dark'
  onToken(token: string): void
  onExpired(): void
  onError(): void
}

/** The script of each provider and the name it takes on `window`. */
const PROVIDERS: Record<CaptchaProvider, { script: string; global: string }> = {
  turnstile: {
    script: 'https://challenges.cloudflare.com/turnstile/v0/api.js',
    global: 'turnstile',
  },
  hcaptcha: { script: 'https://js.hcaptcha.com/1/api.js', global: 'hcaptcha' },
  recaptcha: {
    script: 'https://www.google.com/recaptcha/api.js',
    global: 'grecaptcha',
  },
}

/** The function each provider calls once its script can render. */
const ONLOAD = 'hywarpCaptchaLoaded'

/** The normal widgets are 300 px wide or a little more. */
const NORMAL_WIDTH = 300

const loads = new Map<CaptchaProvider, Promise<CaptchaScript>>()

/**
 * Loads the provider's script, once however often it is asked for. Rejects
 * when the script cannot load, a content blocker being the usual reason; the
 * next call tries again.
 */
export function loadCaptcha(provider: CaptchaProvider): Promise<CaptchaScript> {
  const known = loads.get(provider)
  if (known) return known
  const { script, global } = PROVIDERS[provider]
  const scope = window as unknown as Record<string, unknown>
  const load = new Promise<CaptchaScript>((resolve, reject) => {
    const tag = document.createElement('script')
    scope[ONLOAD] = () => resolve(scope[global] as CaptchaScript)
    tag.src = `${script}?render=explicit&onload=${ONLOAD}`
    tag.async = true
    tag.onerror = () => {
      tag.remove()
      loads.delete(provider)
      reject(new Error('The challenge script did not load.'))
    }
    document.head.append(tag)
  })
  loads.set(provider, load)
  return load
}

/** Shows the challenge in `element`, compact where the normal one would not fit. */
export function mountCaptcha(
  script: CaptchaScript,
  element: HTMLElement,
  options: CaptchaOptions
): CaptchaWidget {
  const id = script.render(element, {
    sitekey: options.siteKey,
    theme: options.theme,
    size: element.clientWidth < NORMAL_WIDTH ? 'compact' : 'normal',
    callback: (token: string) => options.onToken(token),
    'expired-callback': () => options.onExpired(),
    'error-callback': () => options.onError(),
  })
  return {
    reset: () => script.reset(id),
    remove: () => {
      script.remove?.(id)
      element.replaceChildren()
    },
  }
}
