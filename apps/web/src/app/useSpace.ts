import { useCallback, useContext, useEffect, useMemo, useState } from 'react'
import { mapUnknownError, updateSpace } from '../api'
import { BackendContext } from '../domains/backend/BackendProvider'
import { chatsFromThreads } from '../domains/chat/chatsFromThreads'
import type { Selection } from '../domains/credentials/Models'
import { useAgentStatus } from '../domains/overview/useAgentStatus'
import {
  createSpaceDoc,
  listSpaceDocs,
  loadSkillDocs,
  mergeDoc,
  readSpaceDoc,
  retainLoadedDocs,
  saveSpaceDoc,
  type FileSaveUiResult,
} from '../domains/files/spaceFiles'
import type { Agent, Doc } from '../shared/model'
import { rosterFromDetail, rosterFromListed, soulDocsFromAgents } from './spaceRoster'

/** The agents, files and chats of one space, as the server has them. */
export function useSpace(spaceId: string) {
  const backend = useContext(BackendContext)
  const [roster, setRoster] = useState<Agent[]>([])
  const [files, setFiles] = useState<Doc[]>([])
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const reload = useCallback(async () => {
    setLoading(true)
    setError(null)
    try {
      if (backend.detail?.id === spaceId) setRoster(rosterFromDetail(backend.detail))
      else if (backend.space?.id === spaceId) setRoster(rosterFromListed(backend.space))
      if (backend.gitSpace || backend.detail) {
        const loaded = await loadSkillDocs(spaceId, await listSpaceDocs(spaceId))
        setFiles((prev) => retainLoadedDocs(prev, loaded))
      } else {
        setFiles([])
      }
    } catch (err) {
      setError(mapUnknownError(err).message)
      setRoster([])
      setFiles([])
    } finally {
      setLoading(false)
    }
  }, [backend.detail, backend.gitSpace, backend.space, spaceId])

  useEffect(() => {
    void reload()
  }, [reload])

  const agents = useAgentStatus(roster, spaceId)
  const chats = useMemo(
    () => chatsFromThreads(spaceId, backend.space?.threads ?? [], agents),
    [agents, backend.space, spaceId],
  )
  const docs = useMemo(() => {
    const souls = soulDocsFromAgents(roster)
    const listed = files.filter((f) => !souls.some((s) => s.path === f.path && !f.loaded))
    return [...listed, ...souls.filter((s) => !listed.some((d) => d.path === s.path))]
  }, [files, roster])

  const refresh = useCallback(async () => {
    await backend.refresh()
    await reload()
  }, [backend.refresh, reload])

  const reloadFile = useCallback(
    async (path: string) => {
      try {
        const next = await readSpaceDoc(spaceId, path)
        setFiles((prev) => mergeDoc(prev, next))
      } catch (err) {
        setError(err instanceof Error ? err.message : 'Could not read file')
      }
    },
    [spaceId],
  )
  const loadFile = useCallback(
    async (path: string) => {
      const existing = docs.find((d) => d.path === path)
      if (!existing?.loaded || !existing.revision) await reloadFile(path)
    },
    [docs, reloadFile],
  )
  const save = useCallback(
    async (path: string, text: string): Promise<FileSaveUiResult> => {
      const result = await saveSpaceDoc(spaceId, path, text, docs.find((d) => d.path === path)?.revision)
      if (result.ok) {
        setFiles((prev) => mergeDoc(prev, { path, text, revision: result.revision, loaded: true }))
        if (path.endsWith('/SOUL.md')) await backend.refresh()
      }
      return result
    },
    [backend.refresh, docs, spaceId],
  )
  const createFile = useCallback(
    async (path: string, text = '') => {
      const doc = await createSpaceDoc(spaceId, path, text)
      setFiles((prev) => mergeDoc(prev, doc))
      return doc
    },
    [spaceId],
  )
  const setDefaultModel = useCallback(
    async (next: Selection) => {
      await updateSpace(spaceId, { default_model: next.model })
      await refresh()
    },
    [refresh, spaceId],
  )

  return {
    agents,
    files,
    setFiles,
    docs,
    chats,
    loading,
    error: error ?? backend.detailError?.message ?? null,
    defaultModel: backend.detail?.default_model || 'subq-savant-latest',
    setDefaultModel,
    loadFile,
    reloadFile,
    save,
    createFile,
    refresh,
  }
}
