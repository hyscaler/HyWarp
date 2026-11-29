import { useState } from 'react'
import { toast } from 'sonner'
import { linksApi } from '@/api/links'
import type { ShortLink } from '@/api/types'
import { savePng, saveSvg } from '@/lib/qr'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'

/** A link's QR code: a preview, and downloads as SVG or PNG. */
export function LinkQrDialog({
  link,
  onClose,
}: {
  link: ShortLink
  onClose: () => void
}) {
  const [failed, setFailed] = useState(false)
  const url = linksApi.qrUrl(link.id, link.updated_at)
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-sm'>
        <DialogHeader>
          <DialogTitle>QR code of {link.slug}</DialogTitle>
          <DialogDescription>
            It opens {link.short_url} when scanned.
          </DialogDescription>
        </DialogHeader>
        {failed ? (
          <p className='text-sm'>The QR code could not be loaded.</p>
        ) : (
          <img
            src={url}
            alt={`QR code for ${link.short_url}`}
            width={256}
            height={256}
            className='mx-auto aspect-square w-full max-w-64 rounded border bg-white'
            onError={() => setFailed(true)}
          />
        )}
        <div className='flex flex-wrap justify-end gap-2'>
          <Button
            variant='outline'
            disabled={failed}
            onClick={() => saveSvg(url, link.slug)}
          >
            Download SVG
          </Button>
          <Button
            disabled={failed}
            onClick={() =>
              savePng(url, link.slug).catch(() =>
                toast.error('The PNG could not be made. Download the SVG.')
              )
            }
          >
            Download PNG
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}
