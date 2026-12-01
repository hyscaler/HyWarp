import { CircleCheck, Clock, Copy, Globe, Tag } from 'lucide-react'
import { qrFilename } from '@/lib/qr'
import { cn } from '@/lib/utils'

// A sample link drawn in code: what the Links page shows for one link, its
// statistics and its QR code. Every value is made up and uses example.com
// names, except the host of the short link, which is this server's; the
// pages that show it say so.
const SAMPLE = {
  target:
    'example.com/blog/2026/11/how-we-count-clicks-without-keeping-addresses',
  slug: 'launch',
  tag: 'newsletter',
  expires: 'Expires 31 Dec',
  referrers: [
    { host: 'news.example.org', clicks: 412 },
    { host: 'mail.example.net', clicks: 198 },
  ],
}

/** Clicks per day for the sample chart, oldest first. */
const CLICKS = [
  12, 18, 15, 22, 30, 26, 19, 24, 35, 41, 38, 29, 33, 47, 52, 44, 39, 48, 61,
  57, 46, 50, 66, 72, 63, 55, 68, 79, 74, 82,
]
const TOTAL = CLICKS.reduce((sum, clicks) => sum + clicks, 0)
const PEAK = Math.max(...CLICKS)
const BAR_STEP = 4
const CHART_HEIGHT = 40

/** A drawn QR code (version 3, level M), a row per line: a picture, not a link. */
const QR_ROWS = [
  '11111110001010011111001111111',
  '10000010000010000100101000001',
  '10111010100000101000101011101',
  '10111010100100001101001011101',
  '10111010111001110111101011101',
  '10000010101111111000101000001',
  '11111110101010101010101111111',
  '00000000101001010011100000000',
  '10111110000100110101001111100',
  '11000101111000011011101110001',
  '10010010011010000010111110000',
  '11010101001010101001010111010',
  '00000110000100001100000001100',
  '00101000101101110001111110001',
  '10111111000111111000010001100',
  '10100001101111010001100100010',
  '10110011001100110101000001100',
  '10011100100110011111011010101',
  '10100010101000000100101100100',
  '10111100100100101010100100010',
  '10001110111000001100111110111',
  '00000000110101110010100011111',
  '11111110000101111111101011100',
  '10000010110001010001100010000',
  '10111010110110110100111110101',
  '10111010111010011110000001100',
  '10111010100010100011101111110',
  '10000010000100101010110101010',
  '11111110101101000011010110100',
]
/** Blank modules a reader needs around the code. */
const QR_QUIET = 2
const QR_SIDE = QR_ROWS.length + QR_QUIET * 2
/** One rectangle per run of dark modules. */
const QR_PATH = QR_ROWS.map((row, y) =>
  [...row.matchAll(/1+/g)]
    .map(
      (run) =>
        `M${run.index + QR_QUIET} ${y + QR_QUIET}h${run[0].length}v1h-${run[0].length}z`
    )
    .join('')
).join('')

// Sizes inside the cards are in em, and the showcase sets its font size from
// its own width, so the drawing scales as one piece from a phone to a wide
// screen.
const CARD =
  'absolute rounded-[0.9em] border bg-card p-[1.1em] text-card-foreground shadow-xl shadow-black/40'
const CHIP =
  'inline-flex items-center gap-[0.35em] rounded-[0.5em] bg-secondary px-[0.6em] py-[0.25em] text-secondary-foreground [&_svg]:size-[1.1em]'

function LinkCard({ host, className }: { host: string; className?: string }) {
  return (
    <div className={cn(CARD, className)}>
      <div className='flex items-center gap-[0.5em] text-[0.8em] text-muted-foreground'>
        <Globe className='size-[1.1em] shrink-0' />
        <span className='truncate'>{SAMPLE.target}</span>
      </div>
      <div className='mt-[0.3em] flex items-end gap-[0.5em]'>
        {/* From the long address down and across to the short one */}
        <svg
          viewBox='0 0 26 22'
          fill='none'
          stroke='currentColor'
          strokeWidth='2'
          strokeLinecap='round'
          strokeLinejoin='round'
          className='ms-[0.15em] mb-[0.2em] h-[1.9em] w-[2.2em] shrink-0 text-primary'
        >
          <path d='M3 2v5c0 6 4 9 10 9h9M18 12l4 4-4 4' />
        </svg>
        <span className='min-w-0 flex-1 truncate text-[1.35em] font-semibold tracking-tight'>
          {host}/<span className='text-primary'>{SAMPLE.slug}</span>
        </span>
        <span className='flex size-[2.2em] shrink-0 items-center justify-center rounded-[0.5em] border'>
          <Copy className='size-[1em]' />
        </span>
      </div>
      <div className='mt-[0.9em] flex flex-wrap gap-[0.4em] text-[0.72em]'>
        <span className={CHIP}>
          <CircleCheck />
          Active
        </span>
        <span className={CHIP}>
          <Tag />
          {SAMPLE.tag}
        </span>
        <span className={CHIP}>
          <Clock />
          {SAMPLE.expires}
        </span>
      </div>
    </div>
  )
}

function StatsCard({ className }: { className?: string }) {
  return (
    <div className={cn(CARD, className)}>
      <div className='text-[0.8em] text-muted-foreground'>
        Clicks, last 30 days
      </div>
      <div className='text-[1.9em] leading-tight font-semibold tracking-tight tabular-nums'>
        {TOTAL.toLocaleString('en')}
      </div>
      <svg
        viewBox={`0 0 ${CLICKS.length * BAR_STEP} ${CHART_HEIGHT}`}
        preserveAspectRatio='none'
        className='mt-[0.6em] h-[4.6em] w-full fill-primary'
      >
        {CLICKS.map((clicks, day) => {
          const height = (clicks / PEAK) * CHART_HEIGHT
          return (
            <rect
              key={day}
              x={day * BAR_STEP + 0.5}
              y={CHART_HEIGHT - height}
              width={BAR_STEP - 1}
              height={height}
              rx='0.8'
            />
          )
        })}
      </svg>
      <ul className='mt-[0.8em] grid gap-[0.3em] text-[0.75em]'>
        {SAMPLE.referrers.map((referrer) => (
          <li key={referrer.host} className='flex justify-between gap-[1em]'>
            <span className='truncate text-muted-foreground'>
              {referrer.host}
            </span>
            <span className='tabular-nums'>{referrer.clicks}</span>
          </li>
        ))}
      </ul>
    </div>
  )
}

function QrCard({ className }: { className?: string }) {
  return (
    <div className={cn(CARD, 'p-[0.7em]', className)}>
      {/* Dark on white whatever the theme, as a printed code is */}
      <svg
        viewBox={`0 0 ${QR_SIDE} ${QR_SIDE}`}
        shapeRendering='crispEdges'
        className='w-full rounded-[0.4em] bg-white fill-black'
      >
        <path d={QR_PATH} />
      </svg>
      <div className='mt-[0.5em] truncate text-center text-[0.68em] text-muted-foreground'>
        {qrFilename(SAMPLE.slug, 'svg')}
      </div>
    </div>
  )
}

/**
 * Three overlapping cards: a short link, its clicks and its QR code. A
 * picture for sighted visitors; the page says the same in words, so it is
 * hidden from screen readers. `host` is the short-link host of the link.
 */
export function ProductShowcase({
  host,
  className,
}: {
  host: string
  className?: string
}) {
  return (
    <div className={cn('@container', className)} aria-hidden='true'>
      <div className='relative aspect-[10/9] text-[length:3.3cqw]'>
        <LinkCard host={host} className='start-0 top-[3%] w-[78%] -rotate-3' />
        <StatsCard className='end-0 top-[36%] w-[60%] rotate-2' />
        <QrCard className='start-[5%] bottom-[1%] w-[29%] -rotate-6' />
      </div>
    </div>
  )
}
