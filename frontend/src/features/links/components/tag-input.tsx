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
}

/** A link's tags as chips, with an input that adds one on Enter or a comma. */
export function TagInput({ value, onChange, suggestions }: Props) {
  const listId = useId()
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
            <Badge key={tag} variant='secondary' className='gap-1'>
              {tag}
              <button
                type='button'
                className='rounded-sm hover:text-destructive'
                onClick={() => onChange(value.filter((other) => other !== tag))}
              >
                <X />
                <span className='sr-only'>Remove tag {tag}</span>
              </button>
            </Badge>
          ))}
        </div>
      )}
      <Input
        list={listId}
        placeholder='Add a tag and press Enter'
        aria-label='Add a tag'
        autoComplete='off'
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
      {error && <p className='text-sm text-destructive'>{error}</p>}
    </div>
  )
}
