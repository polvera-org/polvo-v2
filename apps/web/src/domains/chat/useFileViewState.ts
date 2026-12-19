import { useContext, useState } from 'react'
import { SpacePrefix, type Doc } from '../../shared/model'
import { planPath, previousPlanPath } from '../plans/flow'

export function useFileViewState(doc: Doc, docs: Doc[], save: (path: string, text: string) => void) {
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
  const [editing, setEditing] = useState(working !== null || !doc.text)
  const text = working ?? doc.text
  const dirty = text !== doc.text
  const name = doc.path.split('/').at(-1)
  const saveFile = () => {
    if (!dirty) return
    save(doc.path, text)
    sessionStorage.removeItem(draftKey)
    setWorking(null)
    setEditing(false)
  }
  const cancelEdit = () => {
    sessionStorage.removeItem(draftKey)
    setWorking(null)
    setEditing(false)
  }
  const onTextChange = (value: string) => {
    sessionStorage.setItem(draftKey, value)
    setWorking(value)
  }
  return { draftKey, mode, setMode, editing, setEditing, text, dirty, name, saveFile, cancelEdit, onTextChange }
}