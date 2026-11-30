import { afterEach, describe, expect, it, vi } from 'vitest'
import { type CaptchaScript, loadCaptcha, mountCaptcha } from './captcha'

const scope = window as unknown as Record<string, unknown>

function tags() {
  return [...document.head.querySelectorAll('script')]
}

/** What the provider's script does once it has loaded. */
function loaded() {
  ;(scope.hywarpCaptchaLoaded as () => void)()
}

function fakeScript(): CaptchaScript {
  return { render: vi.fn(() => 'widget-1'), reset: vi.fn(), remove: vi.fn() }
}

afterEach(() => {
  tags().forEach((tag) => tag.remove())
  for (const name of ['turnstile', 'hcaptcha', 'grecaptcha']) delete scope[name]
})

describe('loadCaptcha', () => {
  it('loads the script once and answers what it put on window', async () => {
    const first = loadCaptcha('turnstile')
    const second = loadCaptcha('turnstile')
    expect(second).toBe(first)
    expect(tags().map((tag) => [tag.src, tag.async])).toEqual([
      [
        'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit&onload=hywarpCaptchaLoaded',
        true,
      ],
    ])
    const script = fakeScript()
    scope.turnstile = script
    loaded()
    await expect(first).resolves.toBe(script)
    // Asked again later: the same script, no second tag.
    await expect(loadCaptcha('turnstile')).resolves.toBe(script)
    expect(tags()).toHaveLength(1)
  })

  it('fails when the script is blocked, and tries again when asked', async () => {
    const blocked = loadCaptcha('hcaptcha')
    expect(tags()[0].src).toBe(
      'https://js.hcaptcha.com/1/api.js?render=explicit&onload=hywarpCaptchaLoaded'
    )
    tags()[0].dispatchEvent(new Event('error'))
    await expect(blocked).rejects.toThrow('The challenge script did not load.')
    expect(tags()).toHaveLength(0)

    const again = loadCaptcha('hcaptcha')
    expect(again).not.toBe(blocked)
    expect(tags()).toHaveLength(1)
    const script = fakeScript()
    scope.hcaptcha = script
    loaded()
    await expect(again).resolves.toBe(script)
  })

  it('knows reCAPTCHA by the name it takes', async () => {
    const load = loadCaptcha('recaptcha')
    expect(tags()[0].src).toBe(
      'https://www.google.com/recaptcha/api.js?render=explicit&onload=hywarpCaptchaLoaded'
    )
    const script = fakeScript()
    scope.grecaptcha = script
    loaded()
    await expect(load).resolves.toBe(script)
  })
})

describe('mountCaptcha', () => {
  function mount(script: CaptchaScript, width: number) {
    const element = document.createElement('div')
    Object.defineProperty(element, 'clientWidth', { value: width })
    element.append(document.createElement('iframe'))
    const options = {
      siteKey: 'site-key',
      theme: 'dark' as const,
      onToken: vi.fn(),
      onExpired: vi.fn(),
      onError: vi.fn(),
    }
    const widget = mountCaptcha(script, element, options)
    const [target, sent] = vi.mocked(script.render).mock.calls[0]
    expect(target).toBe(element)
    return { element, options, widget, sent }
  }

  it('renders with the site key, the theme and a size that fits', () => {
    const { sent } = mount(fakeScript(), 300)
    expect(sent).toMatchObject({
      sitekey: 'site-key',
      theme: 'dark',
      size: 'normal',
    })
    expect(mount(fakeScript(), 299).sent.size).toBe('compact')
  })

  it('passes on what the provider reports', () => {
    const { options, sent } = mount(fakeScript(), 300)
    const report = sent as Record<string, (value?: string) => void>
    report.callback('token-1')
    expect(options.onToken).toHaveBeenCalledWith('token-1')
    report['expired-callback']()
    expect(options.onExpired).toHaveBeenCalledOnce()
    // Providers hand the error callback a code; nobody needs it.
    report['error-callback']('110200')
    expect(options.onError).toHaveBeenCalledWith()
  })

  it('resets and removes the widget it rendered', () => {
    const script = fakeScript()
    const { element, widget } = mount(script, 300)
    widget.reset()
    expect(script.reset).toHaveBeenCalledWith('widget-1')
    widget.remove()
    expect(script.remove).toHaveBeenCalledWith('widget-1')
    expect(element.childElementCount).toBe(0)
  })

  it('empties the element for a provider with no remove', () => {
    const script: CaptchaScript = { render: vi.fn(() => 7), reset: vi.fn() }
    const { element, widget } = mount(script, 300)
    widget.reset()
    expect(script.reset).toHaveBeenCalledWith(7)
    widget.remove()
    expect(element.childElementCount).toBe(0)
  })
})
