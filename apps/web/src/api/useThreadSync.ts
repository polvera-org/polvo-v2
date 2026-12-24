import { useCallback, useEffect, useRef, type Dispatch, type RefObject } from 'react'
import { getThreadSnapshot } from './client'
import { mapUnknownError } from './errors'
import type { ThreadAction, ThreadState } from './reducer'
import { listenToSpace } from './stream'

/**
 * Loads the thread each time the stream opens: its last messages, or after a break all from the
 * oldest one on the page, so that none is missing between them. The reducer holds events until the
 * snapshot is there. It gives back a function that loads the thread once more, for after a load that failed.
 */
export function useThreadSync(
  spaceId: string | null,
  threadId: string | null,
  dispatch: Dispatch<ThreadAction>,
  state: RefObject<ThreadState>,
): () => void {
  const again = useRef(() => {})
  useEffect(() => {
    if (!spaceId || !threadId) return
    // Numbers the loads, so that only the answer to the last one counts.
    let run = 0

    async function load(space: string, thread: string) {
      const mine = ++run
      dispatch({ type: 'loading' })
      try {
        // In a chat that never loaded, the oldest is only the first that arrived live.
        const oldest = state.current.thread ? state.current.messages[0]?.id : undefined
        const snapshot = await getThreadSnapshot(space, thread, oldest ? { from: oldest } : {})
        if (mine === run) dispatch({ type: 'snapshot.loaded', snapshot })
      } catch (err) {
        if (mine === run) dispatch({ type: 'snapshot.failed', error: mapUnknownError(err) })
      }
    }

    again.current = () => void load(spaceId, threadId)
    dispatch({ type: 'loading' })
    const unlisten = listenToSpace(spaceId, {
      open: () => void load(spaceId, threadId),
      lost: () => {
        run += 1
        dispatch({ type: 'connection.status', status: 'reconnecting' })
      },
      event: (event) => dispatch({ type: 'event.received', event }),
    })
    return () => {
      run += 1
      again.current = () => {}
      unlisten()
    }
  }, [spaceId, threadId, dispatch, state])
  return useCallback(() => again.current(), [])
}
