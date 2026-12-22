import { useState } from 'react'
import { posToDOMRect, type Editor } from '@tiptap/react'
import { ArrowSquareOutIcon, LinkBreakIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { keepCaret } from './blockBar'
import { Float } from './Float'
import { isWebAddress, linkAddress } from './links'

/** The words that get a link, with the address they have. Without words, the address is put in as text. */
export type LinkedRange = { from: number; to: number; href: string }

type Props = {
  editor: Editor
  range: LinkedRange
  close: () => void
  openLink?: (href: string) => void
  isFile?: (href: string) => boolean
  prefer: 'above' | 'below'
}

const openPage = (href: string) => void window.open(href, '_blank', 'noopener')

/** The address of a link, to change beside the text. */
export function LinkField({ editor, range: { from, to, href }, close, openLink, isFile, prefer }: Props) {
  const [typed, setTyped] = useState(href)
  const [refused, setRefused] = useState(false)
  // The selection of the editor is still that of before.
  const [before] = useState(() => editor.state.selection)

  /** Back to the text, as it was selected. */
  const leave = () => {
    close()
    editor.commands.setTextSelection(before)
    // At once, and not with the next frame as tiptap does: the next key is for the text, and a phone keeps its keyboard.
    editor.view.focus()
  }
  const remove = () => {
    editor.chain().setTextSelection({ from, to }).unsetLink().run()
    leave()
  }
  const apply = () => {
    if (typed.trim() === href) return leave()
    if (!typed.trim()) return remove()
    const address = linkAddress(typed, isFile)
    if (address === null) return setRefused(true)
    if (from < to) {
      editor.chain().setTextSelection({ from, to }).setLink({ href: address }).run()
      return leave()
    }
    close()
    const mark = { type: 'link', attrs: { href: address } }
    editor
      .chain()
      .insertContentAt(from, { type: 'text', text: typed.trim(), marks: [mark] })
      // What is typed next is no part of the link.
      .command(({ tr }) => !!tr.removeStoredMark(editor.schema.marks.link))
      .run()
    editor.view.focus()
  }
  const open = openLink ?? (isWebAddress(href) ? openPage : undefined)

  return (
    <Float
      at={() => posToDOMRect(editor.view, from, to)}
      text={editor.view.dom}
      prefer={prefer}
      className="md-link-field"
      role="group"
      aria-label="Link"
      onKeyDown={(event) => {
        const { key, metaKey, ctrlKey, nativeEvent, target } = event
        const isEnter = key === 'Enter' && !nativeEvent.isComposing && target instanceof HTMLInputElement
        const isShortcut = (metaKey || ctrlKey) && key.toLowerCase() === 'k'
        if (key !== 'Escape' && !isEnter && !isShortcut) return
        event.preventDefault()
        event.stopPropagation()
        if (key === 'Escape') leave()
        else if (isEnter) apply()
      }}
      onBlur={({ currentTarget, relatedTarget }) => {
        // Another window, to copy the address there, leaves the field open.
        if (document.hasFocus() && !currentTarget.contains(relatedTarget)) close()
      }}
    >
      <div>
        <Input
          bare
          data-autofocus
          aria-label="Address of the link"
          aria-invalid={refused || undefined}
          placeholder="Paste or type an address"
          inputMode="url"
          enterKeyHint="done"
          autoCapitalize="off"
          autoCorrect="off"
          autoComplete="off"
          spellCheck={false}
          value={typed}
          onFocus={(event) => event.currentTarget.select()}
          onChange={(event) => {
            setTyped(event.target.value)
            setRefused(false)
          }}
        />
        {href && open && (
          <Button
            variant="tool"
            title="Open link"
            aria-label="Open link"
            onMouseDown={keepCaret}
            onClick={() => {
              leave()
              open(href)
            }}
          >
            <ArrowSquareOutIcon />
          </Button>
        )}
        {href && (
          <Button variant="tool" title="Remove link" aria-label="Remove link" onMouseDown={keepCaret} onClick={remove}>
            <LinkBreakIcon />
          </Button>
        )}
      </div>
      {refused && <p role="alert">This kind of link cannot be used here.</p>}
    </Float>
  )
}
