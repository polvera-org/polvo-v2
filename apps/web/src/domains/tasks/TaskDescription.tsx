import type { Editor } from '@tiptap/react'
import { useContext, useEffect, useRef, type ReactNode, type RefObject } from 'react'
import type { ProjectBindingInfo } from '../../api'
import { SpacePrefix, type Agent, type Doc, type Open, type SaveFile } from '../../shared/model'
import { Button } from '../../ui/Button'
import { readDraft, setDraft } from '../files/drafts'
import { FileConflictBanner } from '../files/FileConflictBanner'
import { PlainTextEditor } from '../files/PlainTextEditor'
import { useFileViewState } from '../files/useFileViewState'
import { useVisualEditor } from '../files/useVisualEditor'
import { MarkdownDocument } from '../plans/PlanDocument'
import { linkedFile } from '../wiki/noteLinks'
import { bodyOf, setBody } from './taskFile'
import { addLink, linkedPath, linkInText } from './taskLinks'
import type { AddLink } from './useAddFiles'

/**
 * The description of a task, written straight in the page. It is a draft of the whole file, as in the Files
 * view, and saves itself a moment after the last key.
 */
export function TaskDescription({
  doc,
  save,
  agents,
  docs,
  projects,
  open,
  placer,
  addFiles,
  children,
}: {
  doc: Doc
  save: SaveFile
  agents: Agent[]
  docs: Doc[]
  projects: ProjectBindingInfo[]
  open: Open
  /** Gets the function that finds the place for new links. */
  placer: RefObject<(() => AddLink) | null>
  /** For pictures and other files that are pasted. */
  addFiles: (files: File[]) => void
  /** What follows from the description as it is written. */
  children: (body: string) => ReactNode
}) {
  const space = useContext(SpacePrefix)
  const view = useFileViewState(doc, save)
  const body = bodyOf(view.text)
  const VisualEditor = useVisualEditor(view.visual, () => view.setAsMarkdown(true))
  const latest = useRef(view)
  latest.current = view

  /** Moves the draft onto the file as it is now: only the description comes from the draft. */
  const moveDraft = (text: string) => {
    const next = setBody(doc.text, bodyOf(text))
    setDraft(space, doc.path, next === doc.text ? null : { text: next, revision: doc.revision ?? '' })
  }

  // Someone changed the status, the order or the title while the description is being written. That is no conflict.
  const known = useRef(doc)
  useEffect(() => {
    const before = known.current
    known.current = doc
    const draft = readDraft(space, doc.path)
    if (!draft || !doc.revision || draft.revision === doc.revision || draft.revision !== before.revision) return
    const onlyBody = draft.text === setBody(before.text, bodyOf(draft.text))
    if (onlyBody && bodyOf(before.text) === bodyOf(doc.text)) moveDraft(draft.text)
  }, [doc])

  // One save at a time: the next one starts from what the last one wrote.
  const saved = useRef(Promise.resolve())
  const saveNow = () => {
    saved.current = saved.current.then(() => {
      if (!latest.current.conflict) return latest.current.saveFile()
    })
  }
  const waiting = view.dirty && !view.conflict
  useEffect(() => {
    if (!waiting) return
    const timer = window.setTimeout(saveNow, 1000)
    return () => window.clearTimeout(timer)
  }, [waiting, view.text, doc.revision])
  useEffect(() => saveNow, [])

  const linkTarget = (href: string) => {
    const path = linkedPath(href, doc.path, projects)
    return docs.some((other) => other.path === path) ? path : linkedFile(href, { path: doc.path, list: null }, docs)
  }
  const openLink = (href: string) => {
    if (/^(?:https?:|mailto:)/i.test(href)) return void window.open(href, '_blank', 'noopener')
    const file = linkTarget(href)
    if (file) open({ kind: 'file', id: file })
  }

  const editor = useRef<Editor | null>(null)
  /** The editor that the owner has been in. Its caret is where they left it. */
  const visited = useRef<Editor | null>(null)
  useEffect(() => {
    let closed = false
    placer.current = () => {
      const used = editor.current
      const atCaret = used && (used.isFocused || visited.current === used) ? linkInText(used) : null
      return (name, href) => {
        if (closed || atCaret?.(name, href)) return
        const { text, onTextChange } = latest.current
        onTextChange(setBody(text, addLink(bodyOf(text), name, href)))
      }
    }
    return () => {
      closed = true
      placer.current = null
    }
  }, [placer])

  return (
    <>
      <div
        className="task-description"
        onFocus={() => (visited.current = editor.current)}
        onPasteCapture={(event) => {
          const { files, types } = event.clipboardData
          // Office apps add a picture of the text that was copied.
          if (!files.length || types.includes('text/plain')) return
          event.preventDefault()
          event.stopPropagation()
          addFiles([...files])
        }}
        onBlur={() => waiting && saveNow()}
        onKeyDown={(event) => {
          if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== 's') return
          event.preventDefault()
          saveNow()
        }}
      >
        {view.conflict && (
          <FileConflictBanner
            deleted={!doc.revision}
            currentText={bodyOf(doc.text)}
            comparing={view.comparing}
            onCompare={() => view.setComparing(!view.comparing)}
            onSaveMine={() => {
              // On the newest text, so that a new status or title of someone else stays.
              if (doc.revision) moveDraft(view.text)
              else void view.saveMine()
            }}
            onDiscard={view.discard}
          />
        )}
        {view.saveError && (
          <div className="pv-error" role="alert">
            <span>The description is not saved: {view.saveError}</span>
            <Button variant="link" onClick={saveNow}>
              Try again
            </Button>
          </div>
        )}
        {!view.visual ? (
          <PlainTextEditor
            label="Description"
            text={body}
            saved={bodyOf(doc.text) || body}
            change={(next) => view.onTextChange(setBody(view.text, next))}
            autoFocus={false}
          />
        ) : VisualEditor ? (
          <VisualEditor
            label="Description"
            text={body}
            saved={bodyOf(doc.text) || body}
            change={(next) => view.onTextChange(setBody(view.text, next))}
            className="pv-content-markdown"
            openLink={openLink}
            isFile={(href) => !!linkTarget(href)}
            opensLinks
            onEditor={(next) => (editor.current = next)}
          />
        ) : (
          <div className="md-doc pv-content-markdown">
            <MarkdownDocument doc={{ ...doc, text: body }} agents={agents} docs={docs} open={open} />
          </div>
        )}
      </div>
      {children(body)}
    </>
  )
}
