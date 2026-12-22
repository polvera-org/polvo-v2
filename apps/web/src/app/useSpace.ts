import { useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import { listenToSpace, mapUnknownError, updateSpace } from '../api'
import { BackendContext } from '../domains/backend/BackendProvider'
import { chatsFromThreads } from '../domains/chat/chatsFromThreads'
import type { Selection } from '../domains/credentials/Models'
import { applyActivity } from '../domains/overview/overviewActivity'
import { useSpaceUsage } from '../domains/overview/useSpaceUsage'
import { useDraftPaths } from '../domains/files/drafts'
import {
  createSpaceDoc,
  deleteSpaceDoc,
  keepLoadedDocs,
  mergeDoc,
  readSpaceDoc,
  reloadSpaceDocs,
  saveSpaceDoc,
  withDeletedDrafts,
} from '../domains/files/spaceFiles'
import type { Doc, SaveFile } from '../shared/model'
import { rosterFromDetail, rosterFromListed } from './spaceRoster'

/** The agents, files and chats of one space, as the server has them. */
export function useSpace(spaceId: string) {
  const backend = useContext(BackendContext)
  const { detail, space, refresh } = backend
  const [files, setFiles] = useState<Doc[]>([])
  const [filesError, setFilesError] = useState<string | null>(null)
  const current = useRef(files)
  current.current = files
  // Numbers the reloads, so that a slow one never replaces newer files.
  const started = useRef(0)
  const shown = useRef(0)

  // Runs one reload at a time, and one more if a change came in the meantime.
  const reload = useMemo(() => {
    let loading = false
    let changed = false
    return async () => {
      changed = true
      if (loading) return
      loading = true
      while (changed) {
        changed = false
        const run = ++started.current
        try {
          const next = await reloadSpaceDocs(spaceId, () => current.current)
          if (run < shown.current) continue
          shown.current = run
          setFiles((prev) => keepLoadedDocs(prev, next))
          setFilesError(null)
        } catch (err) {
          if (run > shown.current) setFilesError(mapUnknownError(err).message)
        }
      }
      loading = false
    }
  }, [spaceId])

  // Files show even when the stream cannot open.
  useEffect(() => void reload(), [reload])
  useEffect(
    () =>
      listenToSpace(spaceId, {
        open: () => void reload(),
        event: (event) => {
          if (event.kind === 'files.changed' || event.kind === 'projects.changed') void reload()
        },
      }),
    [reload, spaceId],
  )

  /** Shows what a write left on disk. Reloads that started before it are out of date. */
  const wrote = useCallback(
    (change: (docs: Doc[]) => Doc[]) => {
      shown.current = ++started.current
      setFiles(change)
      void reload()
    },
    [reload],
  )

  const roster = useMemo(() => {
    if (detail?.id === spaceId) return rosterFromDetail(detail)
    return space?.id === spaceId ? rosterFromListed(space) : []
  }, [detail, space, spaceId])
  const { usage, usageFailed } = useSpaceUsage(spaceId)
  const agents = useMemo(() => applyActivity(roster, usage), [roster, usage])
  const chats = useMemo(() => chatsFromThreads(spaceId, space?.threads ?? [], agents), [agents, space, spaceId])
  const draftPaths = useDraftPaths()
  const docs = useMemo(() => withDeletedDrafts(files, draftPaths), [files, draftPaths])

  const loadFile = useCallback(
    async (path: string) => {
      try {
        const next = await readSpaceDoc(spaceId, path)
        setFiles((prev) => mergeDoc(prev, next))
      } catch {
        // The file may be gone. The list says so.
        await reload()
      }
    },
    [reload, spaceId],
  )
  const save = useCallback<SaveFile>(
    async (path, text, revision) => {
      const result = await saveSpaceDoc(spaceId, path, text, revision)
      const { conflict } = result.ok ? {} : result
      if (result.ok) wrote((docs) => mergeDoc(docs, { path, text, revision: result.revision, loaded: true }))
      else if (conflict?.current_revision)
        wrote((docs) =>
          mergeDoc(docs, {
            path,
            text: conflict.current_text ?? '',
            revision: conflict.current_revision,
            loaded: true,
          }),
        )
      else if (conflict) wrote((docs) => docs.filter((doc) => doc.path !== path))
      if (result.ok && path.endsWith('/SOUL.md')) void refresh()
      return result
    },
    [refresh, spaceId, wrote],
  )
  const createFile = useCallback(
    async (path: string, text = '') => {
      const doc = await createSpaceDoc(spaceId, path, text)
      wrote((docs) => mergeDoc(docs, doc))
      return doc
    },
    [spaceId, wrote],
  )
  const deleteFile = useCallback(
    async (path: string) => {
      // A file that is only a draft is not on disk.
      if (!current.current.some((doc) => doc.path === path)) return
      await deleteSpaceDoc(spaceId, path)
      wrote((docs) => docs.filter((doc) => doc.path !== path))
    },
    [spaceId, wrote],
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
    usage,
    usageFailed,
    docs,
    chats,
    filesError,
    error: backend.detailError?.message ?? null,
    defaultModel: detail?.default_model || 'subq-savant-latest',
    setDefaultModel,
    loadFile,
    save,
    createFile,
    deleteFile,
    refresh,
  }
}
