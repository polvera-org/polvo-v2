import { useEffect, useRef, useState } from 'react'
import { NodeSelection, type Transaction } from '@tiptap/pm/state'
import type { EditorView } from '@tiptap/pm/view'
import { useEditorState, type Editor } from '@tiptap/react'
import {
  ArrowDownIcon,
  ArrowUpIcon,
  CopySimpleIcon,
  DotsSixVerticalIcon,
  PlusIcon,
  TrashIcon,
} from '@phosphor-icons/react'
import { Menu, type MenuItem } from '../../ui/Menu'
import { addBelow, blockAtCaret, deleteBlock, duplicateBlock, isProperties, moveBlock, nextTo, placeFor } from './blocks'

/** What can be done with a block, for the handle and for the row of buttons on a phone. */
export function blockActions(editor: Editor, pos: number): MenuItem[] {
  const { doc } = editor.state
  const run = (change: (tr: Transaction) => Transaction) => () => {
    editor.view.focus()
    editor.view.dispatch(change(editor.state.tr).scrollIntoView())
  }
  const move = (step: -1 | 1) => {
    const to = nextTo(doc, pos, step)
    return { disabled: to === null, run: run((tr) => moveBlock(tr, pos, to!)) }
  }
  return [
    { name: 'Duplicate', icon: <CopySimpleIcon />, run: run((tr) => duplicateBlock(tr, pos)) },
    { name: 'Move up', icon: <ArrowUpIcon />, ...move(-1) },
    { name: 'Move down', icon: <ArrowDownIcon />, ...move(1) },
    { name: 'Delete', icon: <TrashIcon />, run: run((tr) => deleteBlock(tr, pos)) },
  ]
}

/** Another editor and the panes find only this in the drag, and leave it alone. */
const dragType = 'application/x-polvo-block'

/** The blocks on the page. A widget, such as the caret between two blocks, is none. */
const boxes = (view: EditorView) =>
  [...view.dom.children].filter((el) => !el.matches('.ProseMirror-widget')).map((el) => el.getBoundingClientRect())

/** Where on the page a block starts, and the middle of its first line. */
function placeOf(view: EditorView, pos: number) {
  const { doc } = view.state
  const block = view.nodeDOM(pos) as HTMLElement
  let line: number | null = null
  doc.nodeAt(pos)!.descendants((node, at) => {
    if (line === null && node.isTextblock) line = pos + at + 2
    return line === null
  })
  if (doc.nodeAt(pos)!.isTextblock) line = pos + 1
  const { top, bottom } = line === null ? block.getBoundingClientRect() : view.coordsAtPos(line)
  return (top + bottom) / 2
}

type Props = {
  editor: Editor
  /** Opens the menu of blocks at the caret. */
  addBlock: () => void
}

/**
 * The handle in the margin of the block under the mouse. A click opens what can be done with the block, a drag moves
 * it. It scrolls with the text, because it is placed in the same box.
 */
export function BlockHandle({ editor, addBlock }: Props) {
  // The actions are for the document as it is now.
  useEditorState({ editor, selector: ({ transactionNumber }) => transactionNumber })
  const handle = useRef<HTMLDivElement>(null)
  const [at, setAt] = useState<{ pos: number; top: number; left: number } | null>(null)
  const [shown, show] = useState(false)
  const [line, setLine] = useState<{ top: number; left: number; width: number } | null>(null)
  /** The block that is dragged, and where it would land. */
  const drag = useRef<{ pos: number; to: number | null } | null>(null)

  /** The point of the page in the box that holds the text and the handle, and the edges of the text in it. */
  const inBox = (y: number) => {
    const text = editor.view.dom
    const { paddingLeft, paddingRight } = getComputedStyle(text)
    const left = text.offsetLeft + parseFloat(paddingLeft)
    return {
      top: y - text.getBoundingClientRect().top + text.offsetTop,
      left,
      width: text.offsetLeft + text.offsetWidth - parseFloat(paddingRight) - left,
    }
  }
  /** Undo can take the block away. */
  const isThere = (pos: number) => pos < editor.state.doc.content.size && !editor.state.doc.resolve(pos).depth
  const put = (pos: number) => {
    const { top, left } = inBox(placeOf(editor.view, pos))
    setAt((old) => (old?.pos === pos && old.top === top && old.left === left ? old : { pos, top, left }))
  }

  useEffect(() => {
    if (editor.isDestroyed) return
    const { view } = editor
    const around = view.dom.closest('.md-editor')!.parentElement!
    let frame = 0
    const follow = ({ clientY: y, target, buttons }: MouseEvent) => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        if (handle.current?.contains(target as Node) || handle.current?.querySelector(':popover-open')) return
        // It is not in the way of a selection.
        if (buttons) return show(false)
        const all = boxes(view)
        const index = all.findIndex(({ bottom }, i) => y < (bottom + (all[i + 1]?.top ?? bottom + 12)) / 2)
        const { doc } = view.state
        const found = index >= 0 && y >= all[0].top - 12 && !isProperties(doc.child(index))
        if (found) put(doc.resolve(0).posAtIndex(index, 0))
        show(found)
      })
    }
    const hide = () => {
      cancelAnimationFrame(frame)
      if (!handle.current?.querySelector(':popover-open')) show(false)
    }
    const over = (event: DragEvent) => {
      if (!event.dataTransfer?.types.includes(dragType)) return
      // The text has its own line for what is dropped, which goes by the letter under the mouse.
      event.stopPropagation()
      if (!drag.current) return
      event.preventDefault()
      event.dataTransfer.dropEffect = 'move'
      const all = boxes(view)
      const { doc } = view.state
      const found = all.findIndex(({ top, bottom }) => event.clientY < (top + bottom) / 2)
      const to = placeFor(doc, drag.current.pos, found < 0 ? all.length : found)
      if (to === drag.current.to) return
      drag.current.to = to
      if (to === null) return setLine(null)
      const index = doc.resolve(to).index(0)
      const [above, below] = [all[index - 1], all[index]]
      setLine(inBox(above && below ? (above.bottom + below.top) / 2 : above ? above.bottom + 6 : below.top - 6))
    }
    const leave = ({ relatedTarget }: DragEvent) => {
      if (!drag.current || around.contains(relatedTarget as Node | null)) return
      drag.current.to = null
      setLine(null)
    }
    const drop = (event: DragEvent) => {
      if (!event.dataTransfer?.types.includes(dragType)) return
      event.stopPropagation()
      event.preventDefault()
      const { pos, to } = drag.current ?? {}
      if (pos === undefined || to === undefined || to === null) return
      view.dispatch(moveBlock(view.state.tr, pos, to))
      show(false)
    }
    // A picture above it that arrives, or another width of the window.
    const resized = new ResizeObserver(() =>
      setAt((old) => old && isThere(old.pos) ? { ...old, ...inBox(placeOf(view, old.pos)) } : old),
    )
    resized.observe(view.dom)
    around.addEventListener('mousemove', follow)
    around.addEventListener('mouseleave', hide)
    view.dom.addEventListener('keydown', hide)
    around.addEventListener('dragenter', over, true)
    around.addEventListener('dragover', over, true)
    around.addEventListener('dragleave', leave)
    around.addEventListener('drop', drop, true)
    return () => {
      cancelAnimationFrame(frame)
      resized.disconnect()
      around.removeEventListener('mousemove', follow)
      around.removeEventListener('mouseleave', hide)
      view.dom.removeEventListener('keydown', hide)
      around.removeEventListener('dragenter', over, true)
      around.removeEventListener('dragover', over, true)
      around.removeEventListener('dragleave', leave)
      around.removeEventListener('drop', drop, true)
    }
  }, [editor])

  /** The block that the handle is for: the one under the mouse, or else the one with the caret. */
  const block = shown && at && isThere(at.pos) ? at.pos : blockAtCaret(editor.state)
  return (
    <>
      <div
        ref={handle}
        className="md-handle"
        data-shown={shown || undefined}
        style={at ? { top: at.top, left: at.left } : undefined}
        // By Tab, from the text.
        onFocus={() => !shown && block !== null && put(block)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape') return
          // The browser closes the menu by itself.
          event.stopPropagation()
          editor.view.focus()
        }}
      >
        <Menu
          label="Block"
          title="Drag to move, click for more"
          align="left"
          draggable
          disabled={block === null}
          onPointerDown={() =>
            editor.view.dispatch(editor.state.tr.setSelection(NodeSelection.create(editor.state.doc, block!)))
          }
          // The keys go to the text, where they copy the block or delete it.
          onPointerUp={() => editor.view.focus()}
          onDragStart={({ dataTransfer, clientX, clientY }) => {
            const image = editor.view.nodeDOM(block!) as HTMLElement
            const { left, top } = image.getBoundingClientRect()
            dataTransfer.effectAllowed = 'move'
            dataTransfer.setData(dragType, '')
            dataTransfer.setDragImage(image, Math.max(0, clientX - left), Math.max(0, clientY - top))
            drag.current = { pos: block!, to: null }
          }}
          onDragEnd={() => {
            drag.current = null
            setLine(null)
            show(false)
            editor.view.focus()
          }}
          items={[
            {
              name: 'Add block below',
              icon: <PlusIcon />,
              run: () => {
                editor.view.focus()
                editor.view.dispatch(addBelow(editor.state.tr, block!).scrollIntoView())
                addBlock()
              },
            },
            ...(block === null ? [] : blockActions(editor, block)),
          ].map((item) => ({ ...item, run: () => (show(false), item.run()) }))}
        >
          <DotsSixVerticalIcon weight="bold" />
        </Menu>
      </div>
      {line && <div className="md-drop-line" style={line} />}
    </>
  )
}
