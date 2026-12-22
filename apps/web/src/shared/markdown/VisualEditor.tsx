import { useEffect, useMemo, useRef, useState } from 'react'
import { EditorContent, useEditor, type Editor } from '@tiptap/react'
import { asSaved, asShown } from '../lineEndings'
import { openMarkdown, saveMarkdown } from './markdownDocument'
import { markdownExtensions } from './markdownExtensions'
import './markdown.css'

type Props = {
  label: string
  text: string
  /** The file on disk. Only what the user edits changes in it. */
  saved: string
  change: (text: string) => void
  className?: string
  /** Gets the editor, for a toolbar. */
  onEditor?: (editor: Editor | null) => void
}

/** Edits Markdown as a document. What the user does not touch is written back as it was. */
export function VisualEditor({ text, change, ...props }: Props) {
  const [opened, setOpened] = useState({ text, times: 0 })
  const sent = useRef(text)
  // A text that did not come from this editor is opened anew. Undo cannot go back past it.
  useEffect(() => {
    if (text === sent.current) return
    sent.current = text
    setOpened(({ times }) => ({ text, times: times + 1 }))
  }, [text])
  const send = (next: string) => {
    if (next === sent.current) return
    sent.current = next
    change(next)
  }
  return <OpenedEditor key={opened.times} {...props} text={opened.text} change={send} />
}

function OpenedEditor({ label, text, saved, change, className = '', onEditor }: Props) {
  const shown = asShown(text)
  const file = useMemo(() => openMarkdown(shown), [shown])
  const editor = useEditor({
    extensions: markdownExtensions,
    content: file.content,
    editorProps: {
      attributes: {
        role: 'textbox',
        'aria-multiline': 'true',
        'aria-label': label,
        class: `md-doc ${className}`,
      },
    },
    onUpdate: ({ editor }) => {
      const next = saveMarkdown(editor.state.doc, file, originals)
      change(next === shown ? text : asSaved(next, saved))
    },
  })
  const originals = useMemo(() => editor.schema.nodeFromJSON(file.content), [editor, file])
  useEffect(() => {
    onEditor?.(editor)
    return () => onEditor?.(null)
  }, [editor])
  return <EditorContent editor={editor} />
}
