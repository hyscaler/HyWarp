import { useId, useState } from 'react'
import { X } from 'lucide-react'
import { addTag } from '@/lib/tags'
import { Badge } from '@/components/ui/badge'
import { Input } from '@/components/ui/input'

type Props = {
  value: string[]
  onChange: (tags: string[]) => void
  /** Names the workspace has, offered as the user types. */
  suggestions: string[]
  /** Set by `FormControl`, so the field's label names the input. */
  id?: string
}

/** A link's tags as chips, with an input that adds one on Enter or a comma. */
export function TagInput({ value, onChange, suggestions, id }: Props) {
  const listId = useId()
  const errorId = useId()
  const [text, setText] = useState('')
  const [error, setError] = useState<string | null>(null)

  function add() {
    if (text.trim() === '') {
      setText('')
      return
    }
    const added = addTag(value, text)
    setError(added.error)
    if (added.error === null) {
      onChange(added.tags)
      setText('')
    }
  }

  return (
    <div className='space-y-2'>
      {value.length > 0 && (
        <div className='flex flex-wrap gap-1'>
          {value.map((tag) => (
            <Badge
              key={tag}
              variant='secondary'
              className='gap-0.5 overflow-visible pe-0.5'
            >
              {tag}
              {/* 24px to tap, kept inside the chip's height by the margins */}
              <button
                type='button'
                className='-my-1 inline-flex size-6 items-center justify-center rounded-sm hover:text-destructive'
                onClick={() => onChange(value.filter((other) => other !== tag))}
              >
                <X aria-hidden='true' className='size-3' />
                <span className='sr-only'>Remove tag {tag}</span>
              </button>
            </Badge>
          ))}
        </div>
      )}
      <Input
        id={id}
        list={listId}
        placeholder='Add a tag and press Enter'
        aria-label={id ? undefined : 'Add a tag'}
        autoComplete='off'
        aria-invalid={error !== null}
        aria-describedby={error ? errorId : undefined}
        value={text}
        onChange={(event) => {
          setText(event.target.value)
          setError(null)
        }}
        onKeyDown={(event) => {
          if (event.key === 'Enter' || event.key === ',') {
            event.preventDefault()
            add()
          }
        }}
        onBlur={add}
      />
      <datalist id={listId}>
        {suggestions
          .filter((name) => !value.includes(name))
          .map((name) => (
            <option key={name} value={name} />
          ))}
      </datalist>
      {error && (
        <p id={errorId} role='alert' className='text-sm text-destructive'>
          {error}
        </p>
      )}
    </div>
  )
}
