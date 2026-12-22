import { useEffect, useState, type ReactNode, type RefObject } from 'react'
import { getMarkRange, type ChainedCommands } from '@tiptap/core'
import { closeHistory } from '@tiptap/pm/history'
import { AllSelection, TextSelection, type EditorState, type Selection } from '@tiptap/pm/state'
import { isInTable } from '@tiptap/pm/tables'
import { posToDOMRect, useEditorState, type Editor } from '@tiptap/react'
import {
  ArrowUUpLeftIcon,
  CaretDownIcon,
  CodeIcon,
  DotsSixVerticalIcon,
  LinkIcon,
  PlusIcon,
  TextBIcon,
  TextItalicIcon,
  TextStrikethroughIcon,
} from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { Menu } from '../../ui/Menu'
import { menuOpen } from '../../ui/menuOpen'
import { keepCaret } from './blockBar'
import { blockActions } from './BlockHandle'
import { blockKinds, kindAt } from './blockKinds'
import { blockAtCaret } from './blocks'
import { Float } from './Float'
import type { LinkedRange } from './LinkField'

type Props = {
  editor: Editor
  /** With a finger the buttons stand in a row above the keyboard: over selected text the phone has its own menu. */
  touch: boolean
  /** Gets what the toolbar does with a key that is pressed in the text. It says whether it used the key. */
  keys: RefObject<((event: KeyboardEvent) => boolean) | null>
  /** Opens the field for the address. */
  link: (range: LinkedRange) => void
  /** Opens the menu of blocks, or closes it. */
  addBlock: () => void
}

const apple = /Mac|iPhone|iPad/.test(navigator.platform)
const shortcut = (key: string) => (apple ? `⌘${key}` : `Ctrl+${key}`)

const marks: [name: string, mark: string, keys: string, icon: ReactNode][] = [
  ['Bold', 'bold', shortcut('B'), <TextBIcon />],
  ['Italic', 'italic', shortcut('I'), <TextItalicIcon />],
  ['Strikethrough', 'strike', apple ? '⇧⌘S' : 'Ctrl+Shift+S', <TextStrikethroughIcon />],
  ['Code', 'code', shortcut('E'), <CodeIcon />],
]

/** Whether the selection touches code or a source block, which hold only plain text. */
function inCode({ doc, selection: { from, to } }: EditorState) {
  let code = false
  doc.nodesBetween(from, to, (node) => void (code ||= !!node.type.spec.code))
  return code
}

/** The link around the selection, or else the selected words. */
function linkRange({ doc, schema, selection: { $from, from, to } }: EditorState): LinkedRange {
  const around = getMarkRange($from, schema.marks.link)
  if (!around || around.to < to) return { from, to, href: '' }
  return { ...around, href: schema.marks.link.isInSet(doc.nodeAt(around.from)!.marks)!.attrs.href ?? '' }
}

const show = (row: HTMLDivElement | null) => row?.showPopover()

/** The buttons that format text. */
export function FormatToolbar({ editor, touch, keys, link, addBlock }: Props) {
  // Draws the buttons again when the text or the selection changes.
  useEditorState({ editor, selector: ({ transactionNumber }) => transactionNumber })
  const { state } = editor
  const { selection } = state
  const focused = useFocus(editor)
  const selecting = useMouseDown(editor)
  /** The selection for which Escape has closed the toolbar. */
  const [dismissed, dismiss] = useState<Selection | null>(null)

  const code = inCode(state)
  const isText = selection instanceof TextSelection || selection instanceof AllSelection
  const shown = focused && (touch || (isText && !selection.empty && !code && !selecting && !dismissed?.eq(selection)))
  const range = linkRange(state)

  const run = (change: (chain: ChainedCommands) => ChainedCommands) => {
    editor.view.focus()
    // One undo takes back only this.
    change(editor.chain().command(({ tr }) => !!closeHistory(tr))).run()
  }

  keys.current = (event) => {
    if (event.key === 'Escape' && shown && !touch) {
      dismiss(selection)
      return true
    }
    if (!(event.metaKey || event.ctrlKey) || event.shiftKey || event.altKey || event.key.toLowerCase() !== 'k') return false
    // Without words for a link, the keys open Find anything.
    if (code || !isText || (selection.empty && !range.href)) return false
    link(range)
    return true
  }
  useEffect(() => () => void (keys.current = null), [])

  if (!shown) return null
  const kind = kindAt(selection.$from)
  const block = blockAtCaret(state)
  const buttons = (
    <>
      {touch && (
        <Button
          variant="tool"
          aria-label="Add a block"
          disabled={code || isInTable(state)}
          onMouseDown={keepCaret}
          onClick={addBlock}
        >
          <PlusIcon />
        </Button>
      )}
      {touch && (
        <Button
          variant="tool"
          aria-label="Undo"
          disabled={!editor.can().undo()}
          onMouseDown={keepCaret}
          onClick={() => editor.commands.undo()}
        >
          <ArrowUUpLeftIcon />
        </Button>
      )}
      <Menu
        label="Kind of text"
        aria-label={`Kind of text: ${kind.name}`}
        title={touch ? undefined : 'Kind of text'}
        align="left"
        className="md-kind"
        // A cell of a table holds only a line of text.
        disabled={code || isInTable(state)}
        onMouseDown={keepCaret}
        items={blockKinds.map(({ name, icon, turn }) => ({
          name,
          icon,
          pressed: name === kind.name,
          run: () => run((chain) => (name === kind.name ? chain : turn(chain))),
        }))}
      >
        {touch ? kind.icon : <span>{kind.name}</span>}
        <CaretDownIcon />
      </Menu>
      {marks.map(([name, mark, keys, icon]) => (
        <Button
          key={name}
          variant="tool"
          title={touch ? undefined : `${name} (${keys})`}
          aria-label={name}
          aria-pressed={editor.isActive(mark)}
          disabled={code}
          onMouseDown={keepCaret}
          onClick={() => run((chain) => chain.toggleMark(mark))}
        >
          {icon}
        </Button>
      ))}
      <Button
        variant="tool"
        title={touch ? undefined : `Link (${shortcut('K')})`}
        aria-label="Link"
        aria-pressed={!!range.href}
        disabled={code}
        onMouseDown={keepCaret}
        onClick={() => link(range)}
      >
        <LinkIcon />
      </Button>
      {touch && (
        <Menu
          label="Block"
          disabled={block === null}
          onMouseDown={keepCaret}
          items={block === null ? [] : blockActions(editor, block)}
        >
          <DotsSixVerticalIcon weight="bold" />
        </Menu>
      )}
    </>
  )
  if (touch)
    return (
      <div ref={show} popover="manual" className="md-float md-keys" role="toolbar" aria-label="Formatting">
        {buttons}
      </div>
    )
  return (
    <Float
      at={() => posToDOMRect(editor.view, selection.from, selection.to)}
      text={editor.view.dom}
      className="md-format"
      role="toolbar"
      aria-label="Formatting"
      onKeyDown={(event) => {
        // In the open menu, Escape closes only that.
        if (event.key !== 'Escape' || menuOpen()) return
        event.preventDefault()
        event.stopPropagation()
        dismiss(selection)
        editor.view.focus()
      }}
    >
      {buttons}
    </Float>
  )
}

/** Whether the focus is in the text, or in what floats beside it. */
function useFocus(editor: Editor) {
  const [focused, setFocused] = useState(false)
  useEffect(() => {
    // On a slow page tiptap throws the first editor away before it is on the page, and makes another.
    if (editor.isDestroyed) return
    // A new editor has taken it already.
    setFocused(editor.isFocused)
    const text = editor.view.dom
    const around = text.closest('.md-editor')!.parentElement!
    const isOurs = (target: EventTarget | null) =>
      target instanceof Element && (text.contains(target) || (around.contains(target) && !!target.closest('.md-float')))
    const enter = ({ target }: FocusEvent) => setFocused(isOurs(target))
    const leave = ({ relatedTarget }: FocusEvent) => {
      // It stays when only the window loses the focus.
      if (document.hasFocus() && !isOurs(relatedTarget)) setFocused(false)
    }
    around.addEventListener('focusin', enter)
    around.addEventListener('focusout', leave)
    return () => {
      around.removeEventListener('focusin', enter)
      around.removeEventListener('focusout', leave)
    }
  }, [editor])
  return focused
}

/** Whether the mouse is still selecting, or drags what is selected. */
function useMouseDown(editor: Editor) {
  const [down, setDown] = useState(false)
  useEffect(() => {
    if (editor.isDestroyed) return
    const text = editor.view.dom
    const press = ({ pointerType }: PointerEvent) => setDown(pointerType === 'mouse')
    const lift = () => setDown(false)
    text.addEventListener('pointerdown', press)
    const ends = ['pointerup', 'dragend', 'drop']
    for (const end of ends) window.addEventListener(end, lift, true)
    return () => {
      text.removeEventListener('pointerdown', press)
      for (const end of ends) window.removeEventListener(end, lift, true)
    }
  }, [editor])
  return down
}
