import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { EditorContent, posToDOMRect, useEditor, type Editor } from '@tiptap/react'
import { TextSelection } from '@tiptap/pm/state'
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view'
import { menuOpen } from '../../ui/menuOpen'
import type { Choice } from '../../ui/SearchSelect'
import { asSaved, asShown } from '../lineEndings'
import { blockChoices, putBlock } from './blockKinds'
import { BlockHandle } from './BlockHandle'
import { copiedText, paste, withoutProperties } from './clipboard'
import { Float } from './Float'
import { FormatToolbar } from './FormatToolbar'
import { LinkField, type LinkedRange } from './LinkField'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { markdownExtensions } from './markdownExtensions'
import { putNoteLink, readNoteLink } from './noteLink'
import { bestFirst } from './suggest'
import { SuggestMenu, useSuggestion } from './SuggestMenu'
import './markdown.css'

type Props = {
  label: string
  text: string
  /** The file on disk. Only what the user edits changes in it. */
  saved: string
  change: (text: string) => void
  className?: string
  /** Puts the caret at the start of the text in sight. */
  autoFocus?: boolean
  /** Cmd or Ctrl and a click on a link. */
  openLink?: (href: string) => void
  /** A plain click on a link opens it too, until the user writes here. */
  opensLinks?: boolean
  /** Whether the note of a note link is known to be missing. */
  missingNote?: (name: string) => boolean
  /** Whether an address leads to a file that is there. */
  isFile?: (href: string) => boolean
  /** The notes that `[[` offers. The value is what stands between the brackets of the link. */
  notes?: Choice<string>[]
  /** Gets the editor. */
  onEditor?: (editor: Editor | null) => void
}

/** Edits Markdown as a document. What the user does not touch is written back as it was. */
export function VisualEditor({ text, change, autoFocus, onEditor, ...props }: Props) {
  const [opened, setOpened] = useState({ text, times: 0 })
  const sent = useRef(text)
  const current = useRef<Editor | null>(null)
  const caret = useRef<number | null>(null)
  // A text that did not come from this editor is opened anew. Undo cannot go back past it.
  useEffect(() => {
    if (text === sent.current) return
    sent.current = text
    caret.current = current.current?.isFocused ? current.current.state.selection.head : null
    setOpened(({ times }) => ({ text, times: times + 1 }))
  }, [text])
  const send = (next: string) => {
    if (next === sent.current) return
    sent.current = next
    change(next)
  }
  return (
    <OpenedEditor
      key={opened.times}
      {...props}
      text={opened.text}
      change={send}
      // A text from elsewhere does not take the focus from where the user is.
      autoFocus={autoFocus && !opened.times}
      caret={caret.current}
      onEditor={(editor) => {
        current.current = editor
        onEditor?.(editor)
      }}
    />
  )
}

const blockRows = blockChoices.map(({ name, icon, keywords }) => ({ value: name, label: name, icon, keywords }))

/** Of the buttons above the keyboard of a phone. */
const rowHeight = 44

function OpenedEditor({
  label,
  text,
  saved,
  change,
  className = '',
  autoFocus,
  caret,
  openLink,
  opensLinks,
  missingNote,
  isFile,
  notes = [],
  onEditor,
}: Props & { caret: number | null }) {
  const shown = asShown(text)
  const file = useMemo(() => openMarkdown(shown), [shown])
  const escaped = useRef(false)
  const wasWriting = useRef(false)
  /** Whether Shift was held with the last key, which makes a paste plain. */
  const plain = useRef(false)
  /** The link that is being changed. */
  const [linking, setLinking] = useState<LinkedRange | null>(null)
  const keys = useRef<((event: KeyboardEvent) => boolean) | null>(null)
  /** The same for the open menus. Both can be open: `[[team /h1`. */
  const blockKeys = useRef<((event: KeyboardEvent) => boolean) | null>(null)
  const noteKeys = useRef<((event: KeyboardEvent) => boolean) | null>(null)
  const touch = matchMedia('(pointer: coarse)').matches
  /** Where files were pasted or dropped, which cannot be added. */
  const [refusedAt, setRefusedAt] = useState<DOMRect | null>(null)
  const editor = useEditor({
    extensions: markdownExtensions,
    // The other rules would take the signs in rich text, as in `__init__`, for Markdown.
    enablePasteRules: ['noteLink'],
    content: file.content,
    editorProps: {
      attributes: {
        role: 'textbox',
        'aria-multiline': 'true',
        'aria-label': label,
        class: `md-doc ${className}`,
      },
      // The caret stays clear of the lower edge, where a phone has its keyboard and the row of buttons.
      scrollThreshold: { top: 0, right: 0, bottom: touch ? 48 + rowHeight : 48, left: 0 },
      scrollMargin: { top: 5, right: 5, bottom: touch ? 48 + rowHeight : 48, left: 5 },
      handleDOMEvents: {
        // After Escape, Tab leaves a table, a list or a block of code, where it does something else.
        keydown: (_, { key, shiftKey }) => {
          plain.current = shiftKey && key !== 'Insert'
          // The editor would keep Escape from an open menu.
          if (key === 'Escape' && menuOpen()) return true
          const leaves = key === 'Tab' && escaped.current
          escaped.current = key === 'Escape' || (key === 'Shift' && escaped.current)
          return leaves
        },
        keyup: (_, { key }) => {
          if (key === 'Shift') plain.current = false
        },
        // Before the editor asks, which it does only for a drop on a line of text.
        drop: (view, event) => {
          if (view.dragging || !event.dataTransfer?.files.length) return false
          event.preventDefault()
          setRefusedAt(new DOMRect(event.clientX, event.clientY))
          return true
        },
        mousedown: (view) => {
          wasWriting.current = view.hasFocus()
        },
        click: (_, event) => {
          const link = (event.target as Element).closest('a, .note-link')
          const href = link?.getAttribute('href') ?? link?.getAttribute('data-href')
          if (!href || !openLink || !(event.metaKey || event.ctrlKey || (opensLinks && !wasWriting.current)))
            return false
          event.preventDefault()
          openLink(href)
          return true
        },
      },
      handleKeyDown: (_, event) => {
        if (![blockKeys, noteKeys, keys].some((used) => used.current?.(event))) return false
        event.stopPropagation()
        escaped.current = false
        return true
      },
      transformPasted: withoutProperties,
      clipboardTextSerializer: copiedText,
      handlePaste: (view, event, slice) =>
        paste(view, event, slice, {
          plain: plain.current,
          refuse: () => setRefusedAt(posToDOMRect(view, view.state.selection.head, view.state.selection.head)),
        }),
      decorations: ({ doc }) => {
        const drawn: Decoration[] = []
        if (linking) drawn.push(Decoration.inline(linking.from, linking.to, { class: 'md-link-range' }))
        doc.descendants((node, pos) => {
          if (node.type.name === 'noteLink' && missingNote?.(readNoteLink(node.attrs.inner).name))
            drawn.push(Decoration.node(pos, pos + node.nodeSize, { class: 'note-link-missing' }))
        })
        return DecorationSet.create(doc, drawn)
      },
    },
    onUpdate: ({ editor }) => {
      const next = saveMarkdown(editor.state.doc, file, originals)
      change(next === shown ? text : asSaved(next, saved))
    },
  })
  const [block, setBlock] = useSuggestion(editor, '/')
  const [note, setNote] = useSuggestion(editor, '[[')
  /** At the caret. It writes no "/" in the text, where it would be saved. */
  const addBlock = () => {
    const { head } = editor.state.selection
    setBlock({ from: head, to: head, query: '' })
  }
  const originals = useMemo(() => editor.schema.nodeFromJSON(file.content), [editor, file])
  useLayoutEffect(() => {
    if (autoFocus) focusInSight(editor.view)
    else if (caret !== null) focusAt(editor.view, caret)
  }, [editor])
  useEffect(() => {
    const view = window.visualViewport
    let height = view?.height ?? 0
    // The keyboard of a phone opens over the text. A caret that it covers comes back in sight.
    const keepCaret = () => {
      const before = height
      height = view!.height - (touch ? rowHeight : 0)
      if (!editor.isFocused || view!.scale !== 1) return
      const { bottom } = editor.view.coordsAtPos(editor.state.selection.head)
      if (bottom > height && bottom <= before) editor.commands.scrollIntoView()
    }
    view?.addEventListener('resize', keepCaret)
    return () => view?.removeEventListener('resize', keepCaret)
  }, [editor])
  useEffect(() => {
    onEditor?.(editor)
    return () => onEditor?.(null)
  }, [editor])
  useEffect(() => {
    if (!refusedAt) return
    const timer = window.setTimeout(() => setRefusedAt(null), 4000)
    return () => window.clearTimeout(timer)
  }, [refusedAt])
  return (
    <>
      <EditorContent editor={editor} className="md-editor" />
      {linking ? (
        <LinkField
          editor={editor}
          range={linking}
          close={() => setLinking(null)}
          openLink={openLink}
          isFile={isFile}
          // Above the text the phone has its own menu.
          prefer={touch ? 'below' : 'above'}
        />
      ) : (
        // The note about files takes its place beside the text.
        (touch || !refusedAt) && (
          <FormatToolbar
            editor={editor}
            touch={touch}
            keys={keys}
            link={setLinking}
            addBlock={() => (block ? setBlock(null) : addBlock())}
          />
        )
      )}
      {!touch && <BlockHandle editor={editor} addBlock={addBlock} />}
      {block && (
        <SuggestMenu
          editor={editor}
          label="Add a block"
          match={block}
          rows={bestFirst(blockRows, block.query)}
          choose={(name) => putBlock(editor, blockChoices.find((kind) => kind.name === name)!, block)}
          close={() => setBlock(null)}
          keys={blockKeys}
        />
      )}
      {note && (
        <SuggestMenu
          editor={editor}
          label="Link a note"
          match={note}
          rows={bestFirst(notes, note.query).slice(0, 8)}
          choose={(inner) => putNoteLink(editor, inner, note)}
          close={() => setNote(null)}
          keys={noteKeys}
        />
      )}
      {refusedAt && (
        <Float at={() => refusedAt} text={editor.view.dom} role="status">
          Files cannot be added here yet.
        </Float>
      )}
    </>
  )
}

/** Focuses the editor without moving the text: the caret goes to its start, or to the first whole line in sight. */
function focusInSight(view: EditorView) {
  const { doc } = view.state
  const pane = view.dom.parentElement!.parentElement!
  const first = doc.firstChild!
  // Words typed into the properties by accident would break them.
  let start = first.attrs.label === 'Properties' ? first.nodeSize : 0
  if (pane.scrollTop) {
    const { left } = view.dom.firstElementChild!.getBoundingClientRect()
    start = view.posAtCoords({ left: left + 1, top: pane.getBoundingClientRect().top + 44 })?.pos ?? start
  }
  focusAt(view, start)
}

function focusAt(view: EditorView, caret: number) {
  const { doc, tr } = view.state
  view.dispatch(tr.setSelection(TextSelection.near(doc.resolve(Math.min(caret, doc.content.size)))))
  view.dom.focus({ preventScroll: true })
}
