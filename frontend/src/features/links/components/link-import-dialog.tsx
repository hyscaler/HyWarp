import { useState } from 'react'
import { toast } from 'sonner'
import type { RowProblem } from '@/api/errors'
import { MAX_IMPORT_ROWS } from '@/api/links'
import { fileProblem, importFailure } from '@/lib/link-import'
import { useImportLinks } from '@/hooks/use-links'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table'

/** Imports a CSV file of links: all of them, or none and the rows to fix. */
export function LinkImportDialog({
  workspaceId,
  onClose,
}: {
  workspaceId: number
  onClose: () => void
}) {
  const importLinks = useImportLinks(workspaceId)
  const [file, setFile] = useState<File | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [rows, setRows] = useState<RowProblem[]>([])

  const submit = () => {
    if (!file) return
    const problem = fileProblem(file)
    setRows([])
    setMessage(problem)
    if (problem) return
    importLinks.mutate(file, {
      onSuccess: ({ created }) => {
        toast.success(
          created === 1 ? 'Imported 1 link.' : `Imported ${created} links.`
        )
        onClose()
      },
      onError: (error) => {
        const failure = importFailure(error)
        setMessage(failure.message)
        setRows(failure.rows)
      },
    })
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className='sm:max-w-2xl'>
        <DialogHeader>
          <DialogTitle>Import links</DialogTitle>
          <DialogDescription>
            A CSV file with a header row naming its columns:{' '}
            <code>target_url</code> (required), <code>slug</code>,{' '}
            <code>title</code>, <code>expires_at</code> (UTC, such as
            2030-12-31T23:59:59Z), <code>disabled</code> (true or false) and{' '}
            <code>tags</code> (one name per line of the cell, up to 10). An
            export reads back as it is, tags included, and tags the workspace
            lacks are created. Every row is checked, and nothing is imported
            unless all of them pass. At most {MAX_IMPORT_ROWS} links and 1 MiB.
          </DialogDescription>
        </DialogHeader>
        <div className='grid gap-2'>
          <Label htmlFor='link-import-file'>CSV file</Label>
          <Input
            id='link-import-file'
            type='file'
            accept='.csv,text/csv'
            onChange={(event) => {
              setFile(event.target.files?.[0] ?? null)
              setMessage(null)
              setRows([])
            }}
          />
        </div>
        {message && (
          <p role='alert' className='text-sm text-destructive'>
            {message}
          </p>
        )}
        {rows.length > 0 && (
          <div className='max-h-72 overflow-auto rounded-md border'>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Row</TableHead>
                  <TableHead>Column</TableHead>
                  <TableHead>Problem</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {rows.map((problem, index) => (
                  <TableRow key={index}>
                    <TableCell>{problem.row}</TableCell>
                    <TableCell className='font-mono'>
                      {problem.column ?? ''}
                    </TableCell>
                    <TableCell>{problem.message}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        )}
        <DialogFooter>
          <Button variant='outline' onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={submit} disabled={!file || importLinks.isPending}>
            {importLinks.isPending ? 'Importing...' : 'Import'}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
