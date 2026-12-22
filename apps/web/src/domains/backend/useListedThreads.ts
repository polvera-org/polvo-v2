import { useContext, useEffect, useRef } from 'react'
import { BackendContext } from './BackendProvider'

/**
 * Loads the space again when `ids` has a chat that it does not list yet, such as one that a plan or another
 * device started. It does so once for each chat, because one that is gone stays unknown.
 */
export function useListedThreads(ids: (string | null | undefined)[]) {
  const { refresh, space } = useContext(BackendContext)
  const threads = space?.threads
  const requested = useRef(new Set<string>())
  useEffect(() => {
    const known = new Set([...(threads ?? []).map((thread) => thread.id), ...requested.current])
    const unseen = ids.filter((id): id is string => !!id && !known.has(id))
    if (!unseen.length) return
    for (const id of unseen) requested.current.add(id)
    void refresh()
  }, [refresh, ids, threads])
}
