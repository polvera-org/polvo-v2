import { useEffect, useId, useLayoutEffect, useState, type RefObject } from 'react'
import type { Transaction } from '@tiptap/pm/state'
import { posToDOMRect, type Editor } from '@tiptap/react'
import type { Choice } from '../../ui/SearchSelect'
import { SearchSelectOptions } from '../../ui/SearchSelectOptions'
import '../../ui/search-select.css'
import { keepCaret } from './blockBar'
import { Float } from './Float'
import { matchAt, type Match, type Sign } from './suggest'

/**
 * Where a menu is open for a sign. Only typing the sign opens it: a caret that comes back to such text does not,
 * because Enter would change it. A caret that moves closes it.
 */
export function useSuggestion(editor: Editor, sign: Sign) {
  const [match, setMatch] = useState<Match | null>(null)
  useEffect(() => {
    const follow = ({ transaction: tr }: { transaction: Transaction }) => {
      if (!tr.docChanged && !tr.selectionSet) return
      const now = tr.docChanged ? matchAt(editor.state, sign) : null
      // Undo, Backspace and a paste can also leave the sign alone before the caret.
      const grew = tr.doc.content.size > tr.before.content.size
      const typed = !now?.query && grew && !['history$', 'paste', 'uiEvent'].some((meta) => tr.getMeta(meta))
      setMatch((open) => (now && (open?.from === now.from || typed) ? now : null))
    }
    const close = () => setMatch(null)
    editor.on('transaction', follow)
    editor.on('blur', close)
    return () => {
      editor.off('transaction', follow)
      editor.off('blur', close)
    }
  }, [editor, sign])
  return [match, setMatch] as const
}

type Props = {
  editor: Editor
  label: string
  match: Match
  rows: Choice<string>[]
  choose: (value: string) => void
  close: () => void
  /** Gets what the menu does with a key that is pressed in the text. It says whether it used the key. */
  keys: RefObject<((event: KeyboardEvent) => boolean) | null>
}

/** A list below the caret. The focus stays in the text. */
export function SuggestMenu({ editor, label, match, rows, choose, close, keys }: Props) {
  const id = useId()
  const [picked, pick] = useState<{ value?: string; query: string }>()
  // Other words have another best match.
  const active: Choice<string> | undefined =
    (picked?.query === match.query && rows.find(({ value }) => value === picked.value)) || rows[0]
  const at = active ? rows.indexOf(active) : -1
  const text = editor.view.dom

  const take = (value: string) => {
    close()
    choose(value)
  }
  keys.current = ({ key, metaKey, ctrlKey, altKey, shiftKey }) => {
    // Without a row, all keys are for the text: `/usr/bin` and Enter.
    if (!active || metaKey || ctrlKey || altKey || shiftKey) return false
    const step = { ArrowDown: 1, ArrowUp: -1 }[key]
    if (step) pick({ value: rows.at((at + step) % rows.length)!.value, query: match.query })
    else if (key === 'Enter' || key === 'Tab') take(active.value)
    else if (key === 'Escape') close()
    else return false
    return true
  }
  useEffect(() => () => void (keys.current = null), [])

  useLayoutEffect(() => {
    if (at < 0) return
    text.setAttribute('aria-controls', id)
    text.setAttribute('aria-activedescendant', `${id}-${at}`)
    document.getElementById(`${id}-${at}`)?.scrollIntoView({ block: 'nearest' })
    return () => {
      text.removeAttribute('aria-controls')
      text.removeAttribute('aria-activedescendant')
    }
  }, [text, id, at, match.query])

  if (!active) return null
  return (
    <Float
      at={() => posToDOMRect(editor.view, match.from, match.to)}
      text={text}
      prefer="below"
      className="md-suggest"
      onMouseDown={keepCaret}
    >
      <SearchSelectOptions
        id={id}
        label={label}
        value=""
        visible={rows}
        active={active}
        checked={() => false}
        select={({ value }) => take(value)}
        setHighlight={(value) => pick({ value, query: match.query })}
      />
    </Float>
  )
}
