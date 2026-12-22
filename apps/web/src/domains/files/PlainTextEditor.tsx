import { useLayoutEffect, useRef } from 'react'
import { Textarea } from '../../ui/Input'
import { keepLineEndings } from './lineEndings'

/** A text field that fills its pane. `text` changes only where the user typed: `saved` is the file on disk. */
export function PlainTextEditor({
  label,
  text,
  saved,
  change,
  autoFocus,
}: {
  label: string
  text: string
  saved: string
  change: (text: string) => void
  autoFocus: boolean
}) {
  const field = useRef<HTMLTextAreaElement>(null)
  useLayoutEffect(() => {
    if (!autoFocus) return
    field.current?.setSelectionRange(0, 0)
    field.current?.focus({ preventScroll: true })
    // Only when the editor opens, never while someone types.
  }, [])
  return (
    <Textarea
      bare
      ref={field}
      className="pv-content-text pv-content-textarea"
      aria-label={label}
      spellCheck={false}
      value={text.replace(/\r\n?/g, '\n')}
      onChange={(event) => change(keepLineEndings(event.target.value, text, saved))}
    />
  )
}
