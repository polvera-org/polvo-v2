import { useContext, useRef, useState } from 'react'
import { SpacePrefix, type Doc, type SaveFile } from '../../shared/model'
import { largeTextLimit } from '../../shared/codeText'
import { hasVisualEditor } from './fileKind'
import { readDraft, setDraft, useDraft } from './drafts'

export function useFileViewState(doc: Doc, save: SaveFile) {
  const space = useContext(SpacePrefix)
  const draft = useDraft(doc.path)
  const [mode, setMode] = useState<'preview' | 'raw'>('preview')
  const [wantsEdit, setEditing] = useState<boolean | null>(null)
  const [asMarkdown, setAsMarkdown] = useState(false)
  const [comparing, setComparing] = useState(false)
  const [saveError, setSaveError] = useState<string | null>(null)
  /** The text on its way to the disk. The page can see it there before the answer comes. */
  const sent = useRef<string | null>(null)
  const dirty = draft !== null
  const text = draft?.text ?? doc.text
  // The file on disk. Its length decides, so the editor never changes while someone types.
  const saved = doc.text || text
  const canVisual = hasVisualEditor(doc.path) && saved.length <= largeTextLimit

  /** Saves the draft over `revision`, or over what it started from. The server refuses if the file is at another one. */
  const saveOver = async (revision?: string) => {
    const current = readDraft(space, doc.path)
    if (!current) return
    sent.current = current.text
    const result = await save(doc.path, current.text, revision ?? current.revision)
    sent.current = null
    setSaveError(result.ok || result.conflict ? null : (result.error ?? 'Save failed'))
    // A save whose answer was lost is on disk too.
    const there = !result.ok && result.conflict?.current_text === current.text
    const saved = result.ok ? result.revision : there ? result.conflict?.current_revision : undefined
    if (!saved) return
    const latest = readDraft(space, doc.path)
    // Text typed during the save stays a draft of what was saved.
    setDraft(
      space,
      doc.path,
      latest && latest.text !== current.text ? { text: latest.text, revision: saved } : null,
    )
    setEditing(false)
    setComparing(false)
  }

  return {
    mode,
    setMode,
    // A draft always shows, also when the file on disk is no longer text.
    editing: dirty || (!doc.binary && (wantsEdit ?? (doc.loaded !== false && !doc.text))),
    /** The user chose Edit. A draft and an empty file open the editor by themselves. */
    choseEdit: wantsEdit === true,
    startEditing: () => {
      setAsMarkdown(false)
      setEditing(true)
    },
    canVisual,
    /** Markdown is edited as a document, until the user chooses its text. */
    visual: canVisual && !asMarkdown,
    setAsMarkdown,
    text,
    saved,
    dirty,
    name: doc.path.split('/').at(-1)!,
    /** The file is no longer what the draft started from. */
    conflict:
      dirty &&
      doc.loaded !== false &&
      draft.revision !== doc.revision &&
      doc.text !== draft.text &&
      doc.text !== sent.current,
    comparing,
    setComparing,
    saveError,
    saveFile: () => saveOver(),
    saveMine: () => saveOver(doc.revision ?? ''),
    discard: () => {
      setDraft(space, doc.path, null)
      setEditing(false)
      setComparing(false)
      setSaveError(null)
    },
    onTextChange: (value: string) => {
      const revision = draft?.revision ?? doc.revision ?? ''
      const unchanged = value === doc.text && revision === doc.revision
      setEditing(true)
      setDraft(space, doc.path, unchanged ? null : { text: value, revision })
    },
  }
}
