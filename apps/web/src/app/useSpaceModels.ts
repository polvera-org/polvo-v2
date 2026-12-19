import { useCallback, useContext, useEffect, useMemo, useState } from 'react'
import { mapUnknownError, type MappedApiError } from '../api'
import { BackendContext } from '../domains/chat/ChatPane'
import {
  listSpaceDocs,
  loadSkillDocs,
  mergeDoc,
  readSpaceDoc,
  retainLoadedDocs,
  saveSpaceDoc,
  type FileSaveUiResult,
} from '../domains/workspace/spaceFiles'
import { type Agent, type Doc } from '../shared/model'
import { rosterFromDetail, rosterFromListed, soulDocsFromAgents } from './spaceRoster'

export function useSpaceModels(current: string) {
  const live = useContext(BackendContext)
  const authed = live.status === 'authed'
  const [agents, setAgents] = useState<Agent[]>([])
  const [files, setFiles] = useState<Doc[]>([])
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<MappedApiError | string | null>(null)
  const spaceId = authed ? current : ''

  const reload = useCallback(async () => {
    if (!authed || !spaceId) return
    setLoading(true)
    setError(null)
    try {
      if (live.detail && live.detail.id === spaceId) {
        setAgents(rosterFromDetail(live.detail))
      } else if (live.space && live.space.id === spaceId) {
        setAgents(rosterFromListed(live.space))
      }
      if (live.gitSpace || live.detail) {
        const listed = await listSpaceDocs(spaceId)
        const loaded = await loadSkillDocs(spaceId, listed)
        setFiles((prev) => loaded.reduce(mergeDoc, retainLoadedDocs(prev, listed)))
      } else {
        setFiles([])
      }
    } catch (err) {
      setError(mapUnknownError(err))
      setAgents([])
      setFiles([])
    } finally {
      setLoading(false)
    }
  }, [authed, live.detail, live.gitSpace, live.space, spaceId])

  useEffect(() => {
    void reload()
  }, [reload])

  const docs = useMemo(() => {
    const souls = soulDocsFromAgents(agents)
    const withoutDup = files.filter((f) => !souls.some((s) => s.path === f.path && !f.loaded))
    return [...withoutDup, ...souls.filter((s) => !withoutDup.some((d) => d.path === s.path))]
  }, [agents, files])

  const loadFile = useCallback(
    async (path: string, force = false) => {
      if (!spaceId) return
      const existing = docs.find((d) => d.path === path)
      if (existing?.loaded && existing.revision && !force) return
      try {
        const next = await readSpaceDoc(spaceId, path)
        setFiles((prev) => mergeDoc(prev, next))
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Could not read file')
      }
    },
    [docs, spaceId],
  )

  const reloadFile = useCallback(async (path: string) => loadFile(path, true), [loadFile])

  const save = useCallback(
    async (path: string, text: string): Promise<FileSaveUiResult> => {
      if (!spaceId) return { ok: false, error: 'No space selected' }
      const currentDoc = docs.find((d) => d.path === path)
      const result = await saveSpaceDoc(spaceId, path, text, currentDoc?.revision)
      if (result.ok) {
        setFiles((prev) => mergeDoc(prev, { path, text, revision: result.revision, loaded: true }))
        if (path.endsWith('/SOUL.md')) await live.refresh()
      }
      return result
    },
    [docs, live, spaceId],
  )

  return {
    authed,
    loading,
    error,
    agents,
    files,
    docs,
    setFiles,
    loadFile,
    reloadFile,
    save,
    reload,
    live,
  }
}
