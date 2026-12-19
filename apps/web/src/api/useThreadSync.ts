import { useEffect, type Dispatch } from 'react'
import { getThreadSnapshot } from './client'
import { mapUnknownError } from './errors'
import type { ThreadAction } from './reducer'
import { subscribeSpaceEvents } from './stream'

export function useThreadSync(
  spaceId: string | null,
  threadId: string | null,
  resyncNonce: number,
  dispatch: Dispatch<ThreadAction>,
) {
  useEffect(() => {
    if (!spaceId || !threadId) return
    let disposed = false
    let unsubscribe: (() => void) | null = null

    dispatch({ type: 'loading' })

    void (async () => {
      try {
        const snapshot = await getThreadSnapshot(spaceId, threadId)
        if (disposed) return
        dispatch({ type: 'snapshot.loaded', snapshot })

        unsubscribe = subscribeSpaceEvents({
          spaceId,
          afterCursor: snapshot.cursor,
          onOpen: () => {
            if (!disposed) dispatch({ type: 'connection.status', status: 'connected' })
          },
          onEvent: (event) => {
            if (!disposed) dispatch({ type: 'event.received', event })
          },
          onError: () => {
            if (!disposed) dispatch({ type: 'connection.status', status: 'reconnecting' })
          },
        })
      } catch (err) {
        if (disposed) return
        dispatch({ type: 'connection.status', status: 'error' })
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
      }
    })()

    return () => {
      disposed = true
      if (unsubscribe) unsubscribe()
    }
  }, [spaceId, threadId, resyncNonce, dispatch])
}

export function useThreadResync(
  needsResync: boolean,
  spaceId: string | null,
  threadId: string | null,
  resync: () => void,
) {
  useEffect(() => {
    if (needsResync && spaceId && threadId) resync()
  }, [needsResync, spaceId, threadId, resync])
}

export function useThreadOnlineResync(
  spaceId: string | null,
  threadId: string | null,
  resync: () => void,
) {
  useEffect(() => {
    if (!spaceId || !threadId) return
    const handleOnline = () => resync()
    window.addEventListener('online', handleOnline)
    return () => window.removeEventListener('online', handleOnline)
  }, [spaceId, threadId, resync])
}