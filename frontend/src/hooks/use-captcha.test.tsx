import {
  callOf,
  jsonResponse,
  makeQueryClient,
  mockFetch,
  wrapperFor,
} from '@/test/helpers'
import { act, renderHook, waitFor } from '@testing-library/react'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ApiError } from '@/api/errors'
import {
  type CaptchaOptions,
  type CaptchaScript,
  loadCaptcha,
  mountCaptcha,
} from '@/lib/captcha'
import {
  CAPTCHA_BLOCKED,
  CAPTCHA_FAILED,
  CAPTCHA_MISSING,
  useCaptcha,
  useCaptchaStatus,
} from './use-captcha'

vi.mock('@/lib/captcha', () => ({
  loadCaptcha: vi.fn(),
  mountCaptcha: vi.fn(),
}))

const ON = { enabled: true, provider: 'hcaptcha', site_key: 'site-key' }
const OFF = { enabled: false }
const script: CaptchaScript = { render: vi.fn(), reset: vi.fn() }
const widget = { reset: vi.fn(), remove: vi.fn() }

/** What the server says of a challenge it refused. */
function refusal(message: string) {
  return new ApiError(422, { errors: { captcha_token: message } })
}

type Props = { when: 'always' | 'asked'; theme: 'light' | 'dark' }

function setup(when: Props['when'], theme: Props['theme'] = 'light') {
  return renderHook((props: Props) => useCaptcha(props.when, props.theme), {
    initialProps: { when, theme },
    wrapper: wrapperFor(makeQueryClient()),
  })
}

/** The hook with the server's CAPTCHA on and a place for the widget. */
async function shown(theme: Props['theme'] = 'light') {
  mockFetch(jsonResponse(ON))
  const view = setup('always', theme)
  await waitFor(() => expect(view.result.current.shown).toBe(true))
  const element = document.createElement('div')
  act(() => view.result.current.attach(element))
  return { ...view, element }
}

/** What the hook handed the widget most recently. */
function options(): CaptchaOptions {
  return vi.mocked(mountCaptcha).mock.lastCall![2]
}

beforeEach(() => {
  vi.mocked(loadCaptcha).mockReset().mockResolvedValue(script)
  vi.mocked(mountCaptcha).mockReset().mockReturnValue(widget)
  widget.reset.mockReset()
  widget.remove.mockReset()
})

describe('useCaptchaStatus', () => {
  it('loads whether the forms carry a challenge', async () => {
    const fetch = mockFetch(jsonResponse(ON))
    const { result } = renderHook(() => useCaptchaStatus(), {
      wrapper: wrapperFor(makeQueryClient()),
    })
    await waitFor(() => expect(result.current.data).toEqual(ON))
    expect(callOf(fetch).url).toBe('/api/v1/auth/captcha')
  })
})

describe('useCaptcha', () => {
  it('does nothing on a form that was not asked for a challenge', () => {
    const fetch = mockFetch()
    const { result } = setup('asked')
    expect(fetch).not.toHaveBeenCalled()
    expect(result.current).toMatchObject({
      shown: false,
      loading: false,
      message: null,
    })
    expect(result.current.take()).toEqual({ ok: true })
    expect(loadCaptcha).not.toHaveBeenCalled()
  })

  it('loads no script when the server has no CAPTCHA', async () => {
    const fetch = mockFetch(jsonResponse(OFF))
    const { result } = setup('always')
    await waitFor(() => expect(fetch).toHaveBeenCalledOnce())
    act(() => result.current.attach(document.createElement('div')))
    expect(result.current.shown).toBe(false)
    expect(result.current.take()).toEqual({ ok: true })
    expect(loadCaptcha).not.toHaveBeenCalled()
  })

  it('shows the widget and hands its token to the form', async () => {
    mockFetch(jsonResponse(ON))
    const { result } = setup('always')
    await waitFor(() => expect(result.current.shown).toBe(true))
    // Nowhere to put it yet.
    expect(result.current.loading).toBe(true)
    expect(loadCaptcha).not.toHaveBeenCalled()

    const element = document.createElement('div')
    act(() => result.current.attach(element))
    expect(loadCaptcha).toHaveBeenCalledWith('hcaptcha')
    await waitFor(() => expect(result.current.loading).toBe(false))
    expect(mountCaptcha).toHaveBeenCalledWith(
      script,
      element,
      expect.objectContaining({ siteKey: 'site-key', theme: 'light' })
    )

    // Submitting before the challenge is solved says so, and sends nothing.
    expect(result.current.message).toBeNull()
    let taken: unknown
    act(() => {
      taken = result.current.take()
    })
    expect(taken).toEqual({ ok: false })
    expect(result.current.message).toBe(CAPTCHA_MISSING)

    act(() => options().onToken('token-1'))
    expect(result.current.message).toBeNull()
    expect(result.current.take()).toEqual({
      ok: true,
      captcha_token: 'token-1',
    })

    act(() => options().onExpired())
    act(() => {
      taken = result.current.take()
    })
    expect(taken).toEqual({ ok: false })
  })

  it('says when the challenge fails, until it passes', async () => {
    const { result } = await shown()
    await waitFor(() => expect(mountCaptcha).toHaveBeenCalled())
    act(() => options().onToken('token-1'))
    act(() => options().onError())
    expect(result.current.message).toBe(CAPTCHA_FAILED)
    act(() => {
      expect(result.current.take()).toEqual({ ok: false })
    })
    expect(result.current.message).toBe(CAPTCHA_FAILED)
    act(() => options().onToken('token-2'))
    expect(result.current.message).toBeNull()
    expect(result.current.take()).toEqual({
      ok: true,
      captcha_token: 'token-2',
    })
  })

  it('says when the script is blocked', async () => {
    vi.mocked(loadCaptcha).mockRejectedValue(new Error('blocked'))
    const { result } = await shown()
    await waitFor(() => expect(result.current.message).toBe(CAPTCHA_BLOCKED))
    expect(result.current.loading).toBe(false)
    expect(mountCaptcha).not.toHaveBeenCalled()
    act(() => {
      expect(result.current.take()).toEqual({ ok: false })
    })
    expect(result.current.message).toBe(CAPTCHA_BLOCKED)
  })

  it('starts a fresh challenge after the server answered', async () => {
    const { result } = await shown()
    await waitFor(() => expect(mountCaptcha).toHaveBeenCalled())
    act(() => options().onToken('token-1'))

    const refused = 'The challenge was not passed. Try it again.'
    act(() => result.current.settle(refusal(refused)))
    expect(widget.reset).toHaveBeenCalledOnce()
    expect(result.current.message).toBe(refused)
    act(() => {
      expect(result.current.take()).toEqual({ ok: false })
    })

    // Another failure, or none at all: a fresh challenge, no message.
    act(() => options().onToken('token-2'))
    act(() => result.current.settle(new ApiError(409)))
    expect(widget.reset).toHaveBeenCalledTimes(2)
    expect(result.current.message).toBeNull()
    act(() => result.current.settle())
    expect(widget.reset).toHaveBeenCalledTimes(3)
    expect(result.current.message).toBeNull()
  })

  it('draws the widget again when the theme changes', async () => {
    const { result, rerender } = await shown('light')
    await waitFor(() => expect(mountCaptcha).toHaveBeenCalledOnce())
    act(() => options().onToken('token-1'))
    rerender({ when: 'always', theme: 'dark' })
    expect(widget.remove).toHaveBeenCalledOnce()
    await waitFor(() => expect(mountCaptcha).toHaveBeenCalledTimes(2))
    expect(options().theme).toBe('dark')
    // The token belonged to the widget that is gone.
    await waitFor(() => expect(result.current.take()).toEqual({ ok: false }))
  })

  it('leaves the page alone once the form is gone', async () => {
    let finish: (loaded: CaptchaScript) => void = () => {}
    vi.mocked(loadCaptcha).mockReturnValue(
      new Promise((resolve) => {
        finish = resolve
      })
    )
    const loading = await shown()
    loading.unmount()
    await act(async () => finish(script))
    expect(mountCaptcha).not.toHaveBeenCalled()
    expect(widget.remove).not.toHaveBeenCalled()

    let fail: (reason: Error) => void = () => {}
    vi.mocked(loadCaptcha).mockReturnValue(
      new Promise((_, reject) => {
        fail = reject
      })
    )
    const blocked = await shown()
    blocked.unmount()
    await act(async () => fail(new Error('blocked')))
    expect(blocked.result.current.message).toBeNull()

    // A widget that was drawn is removed with its form.
    vi.mocked(loadCaptcha).mockResolvedValue(script)
    const drawn = await shown()
    await waitFor(() => expect(mountCaptcha).toHaveBeenCalledOnce())
    drawn.unmount()
    expect(widget.remove).toHaveBeenCalledOnce()
  })

  it('appears on a form only once the server asks for it', async () => {
    const fetch = mockFetch(jsonResponse(ON))
    const { result } = setup('asked')
    // Wrong password: no challenge.
    act(() => result.current.settle(new ApiError(401)))
    expect(result.current.shown).toBe(false)
    expect(fetch).not.toHaveBeenCalled()

    act(() => result.current.settle(refusal(CAPTCHA_MISSING)))
    // Said at once, before the widget is there.
    expect(result.current.message).toBe(CAPTCHA_MISSING)
    await waitFor(() => expect(result.current.shown).toBe(true))
    act(() => result.current.attach(document.createElement('div')))
    await waitFor(() => expect(mountCaptcha).toHaveBeenCalledOnce())
    expect(result.current.message).toBe(CAPTCHA_MISSING)
    act(() => options().onToken('token-1'))
    expect(result.current.message).toBeNull()
    expect(result.current.take()).toEqual({
      ok: true,
      captcha_token: 'token-1',
    })
  })
})
