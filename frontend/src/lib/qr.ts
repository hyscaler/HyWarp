/** Side of a downloaded PNG, in pixels: sharp enough to print. */
export const QR_PNG_SIZE = 1024

/** The file name of a link's QR code download. */
export function qrFilename(slug: string, extension: 'svg' | 'png'): string {
  return `qr-${slug}.${extension}`
}

/** Starts a download of `href` under `filename`. */
function save(href: string, filename: string) {
  const anchor = document.createElement('a')
  anchor.href = href
  anchor.download = filename
  document.body.append(anchor)
  anchor.click()
  anchor.remove()
}

/** Downloads the SVG the server serves at `url`. */
export function saveSvg(url: string, slug: string) {
  save(url, qrFilename(slug, 'svg'))
}

function load(url: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image()
    image.onload = () => resolve(image)
    image.onerror = () => reject(new Error('The QR code could not be loaded.'))
    image.src = url
  })
}

/**
 * Draws the SVG at `url` on a white canvas and downloads it as a PNG. The
 * image comes from the same origin, so the canvas stays readable.
 */
export async function savePng(
  url: string,
  slug: string,
  size: number = QR_PNG_SIZE
) {
  const image = await load(url)
  const canvas = document.createElement('canvas')
  canvas.width = size
  canvas.height = size
  const context = canvas.getContext('2d')
  if (!context) throw new Error('A PNG cannot be drawn in this browser.')
  context.fillStyle = '#ffffff'
  context.fillRect(0, 0, size, size)
  context.drawImage(image, 0, 0, size, size)
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, 'image/png')
  )
  if (!blob) throw new Error('A PNG cannot be drawn in this browser.')
  const href = URL.createObjectURL(blob)
  try {
    save(href, qrFilename(slug, 'png'))
  } finally {
    URL.revokeObjectURL(href)
  }
}
