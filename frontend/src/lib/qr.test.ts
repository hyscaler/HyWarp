import { afterEach, describe, expect, it, vi } from 'vitest'
import { QR_PNG_SIZE, qrFilename, savePng, saveSvg } from './qr'

/** Records the anchors clicked, as downloads. */
function watchDownloads() {
  const downloads: Array<{ href: string; name: string }> = []
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (
    this: HTMLAnchorElement
  ) {
    downloads.push({
      href: this.getAttribute('href') ?? '',
      name: this.download,
    })
  })
  return downloads
}

/** jsdom has no object URLs; the stubs are removed after each test. */
function stubObjectUrls(create: () => string, revoke: (href: string) => void) {
  Object.assign(URL, { createObjectURL: create, revokeObjectURL: revoke })
}

/** An `Image` that loads, or fails, as soon as its source is set. */
function stubImage(loads: boolean) {
  class FakeImage {
    onload: (() => void) | null = null
    onerror: (() => void) | null = null
    set src(_value: string) {
      queueMicrotask(() => (loads ? this.onload?.() : this.onerror?.()))
    }
  }
  vi.stubGlobal('Image', FakeImage)
}

function stubCanvas(options: { context: boolean; blob: boolean }) {
  const context = {
    fillStyle: '',
    fillRect: vi.fn(),
    drawImage: vi.fn(),
  }
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(((
    kind: string
  ) => (options.context && kind === '2d' ? context : null)) as never)
  vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation(
    (callback) => callback(options.blob ? new Blob(['png']) : null)
  )
  return context
}

describe('qrFilename', () => {
  it('names the file after the slug', () => {
    expect(qrFilename('launch', 'svg')).toBe('qr-launch.svg')
    expect(qrFilename('launch', 'png')).toBe('qr-launch.png')
  })
})

describe('saveSvg', () => {
  afterEach(() => vi.restoreAllMocks())

  it('downloads the image the server serves', () => {
    const downloads = watchDownloads()
    saveSvg('/api/v1/links/7/qr.svg?v=1', 'launch')
    expect(downloads).toEqual([
      { href: '/api/v1/links/7/qr.svg?v=1', name: 'qr-launch.svg' },
    ])
    expect(document.querySelector('a[download]')).toBeNull()
  })
})

describe('savePng', () => {
  afterEach(() => {
    vi.restoreAllMocks()
    Reflect.deleteProperty(URL, 'createObjectURL')
    Reflect.deleteProperty(URL, 'revokeObjectURL')
  })

  it('draws the image on a white canvas and downloads the PNG', async () => {
    const downloads = watchDownloads()
    stubImage(true)
    const context = stubCanvas({ context: true, blob: true })
    const create = vi.fn(() => 'blob:png')
    const revoke = vi.fn()
    stubObjectUrls(create, revoke)

    await savePng('/api/v1/links/7/qr.svg?v=1', 'launch')

    expect(context.fillStyle).toBe('#ffffff')
    expect(context.fillRect).toHaveBeenCalledWith(
      0,
      0,
      QR_PNG_SIZE,
      QR_PNG_SIZE
    )
    expect(context.drawImage).toHaveBeenCalledTimes(1)
    expect(downloads).toEqual([{ href: 'blob:png', name: 'qr-launch.png' }])
    expect(revoke).toHaveBeenCalledWith('blob:png')
  })

  it('uses the size it is given', async () => {
    watchDownloads()
    stubImage(true)
    const context = stubCanvas({ context: true, blob: true })
    stubObjectUrls(() => 'blob:png', vi.fn())
    await savePng('/x', 'a', 64)
    expect(context.fillRect).toHaveBeenCalledWith(0, 0, 64, 64)
  })

  it('releases the blob even when the download fails', async () => {
    stubImage(true)
    stubCanvas({ context: true, blob: true })
    const revoke = vi.fn()
    stubObjectUrls(() => 'blob:png', revoke)
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {
      throw new Error('blocked')
    })
    await expect(savePng('/x', 'a')).rejects.toThrow('blocked')
    expect(revoke).toHaveBeenCalledWith('blob:png')
  })

  it('fails when the image does not load', async () => {
    stubImage(false)
    await expect(savePng('/x', 'a')).rejects.toThrow('could not be loaded')
  })

  it('fails without a canvas context', async () => {
    stubImage(true)
    stubCanvas({ context: false, blob: true })
    await expect(savePng('/x', 'a')).rejects.toThrow('cannot be drawn')
  })

  it('fails when the canvas yields no PNG', async () => {
    stubImage(true)
    stubCanvas({ context: true, blob: false })
    await expect(savePng('/x', 'a')).rejects.toThrow('cannot be drawn')
  })
})
