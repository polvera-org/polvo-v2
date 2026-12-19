import { useContext, useEffect, useState } from 'react'
import { SpacePrefix, type Doc, type FileSaveUiResult, type SaveFile } from '../../shared/model'
import { planPath, previousPlanPath } from '../plans/flow'

function asResult(value: void | FileSaveUiResult): FileSaveUiResult {
  if (!value) return { ok: true }
  return value
}

export function useFileViewState(doc: Doc, docs: Doc[], save: SaveFile) {
  const draftKey = `${useContext(SpacePrefix)}polvo:file-draft:${doc.path}`
  const [working, setWorking] = useState<string | null>(() => {
    const draft = sessionStorage.getItem(draftKey)
    if (
      draft !== null ||
      draftKey !== `polvo:file-draft:${planPath}` ||
      docs.some((d) => d.path === previousPlanPath)
    )
      return draft
    const oldKey = `polvo:file-draft:${previousPlanPath}`
    const old = sessionStorage.getItem(oldKey)
    if (old !== null) {
      sessionStorage.setItem(draftKey, old)
      sessionStorage.removeItem(oldKey)
    }
    return old
  })
  const [mode, setMode] = useState<'preview' | 'raw'>('preview')
  const [editing, setEditing] = useState(working !== null || (doc.loaded !== false && !doc.text))
  useEffect(() => {
    if (working !== null) return
    if (doc.loaded === false) {
      setEditing(false)
      return
    }
    if (!doc.text) setEditing(true)
  }, [doc.loaded, doc.path, doc.text, working])
  const [conflictInfo, setConflictInfo] = useState<{
    current_revision: string
    current_text?: string
    message: string
  } | null>(null)
  const [comparing, setComparing] = useState(false)
  const [saveError, setSaveError] = useState<string | null>(null)
  const text = working ?? doc.text
  const dirty = text !== doc.text
  const name = doc.path.split('/').at(-1)
  const saveFile = async () => {
    if (!dirty) return
    const result = asResult(await save(doc.path, text))
    if (!result.ok) {
      if (result.conflict) setConflictInfo(result.conflict)
      else setSaveError(result.error ?? 'Save failed')
      return
    }
    sessionStorage.removeItem(draftKey)
    setWorking(null)
    setEditing(false)
    setConflictInfo(null)
    setSaveError(null)
  }
  const cancelEdit = () => {
    sessionStorage.removeItem(draftKey)
    setWorking(null)
    setEditing(false)
    setConflictInfo(null)
    setSaveError(null)
  }
  const onTextChange = (value: string) => {
    sessionStorage.setItem(draftKey, value)
    setWorking(value)
  }
  return {
    draftKey,
    mode,
    setMode,
    editing,
    setEditing,
    text,
    dirty,
    name,
    saveFile,
    cancelEdit,
    onTextChange,
    conflictInfo,
    comparing,
    setComparing,
    saveError,
    keepDraft: () => setConflictInfo(null),
    acceptReload: () => {
      sessionStorage.removeItem(draftKey)
      setWorking(null)
      setEditing(false)
      setConflictInfo(null)
      setSaveError(null)
      setComparing(false)
    },
  }
}
