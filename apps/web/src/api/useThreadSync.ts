import { useCallback, useEffect, useRef, type Dispatch, type RefObject } from 'react'
import { getThreadSnapshot } from './client'
import type { ThreadAction, ThreadState } from './reducer'
import { listenToSpace } from './stream'

/** A load that fails sooner says so only then, so that the reader sees that it tried. */
const MIN_FAIL_MS = 600

/**
 * Loads the thread each time the stream opens: its last messages, or after a break all from the
 * oldest one on the page, so that none is missing between them. The reducer holds events until the
 * snapshot is there. `insert` gets each function that changes what the reader sees, to do something
 * just before and after. It gives back a function that loads the thread once more, for after a load that failed.
 */
export function useThreadSync(
  spaceId: string | null,
  threadId: string | null,
  dispatch: Dispatch<ThreadAction>,
  state: RefObject<ThreadState>,
  insert: (show: () => void) => void,
): () => void {
  const again = useRef(() => {})
  useEffect(() => {
    if (!spaceId || !threadId) return
    // Numbers the loads, so that only the answer to the last one counts.
    let run = 0

    async function load(space: string, thread: string) {
      const mine = ++run
      const started = Date.now()
      dispatch({ type: 'loading' })
      try {
        // In a chat that never loaded, the oldest is only the first that arrived live.
        const oldest = state.current.thread ? state.current.messages[0]?.id : undefined
        const snapshot = await getThreadSnapshot(space, thread, oldest ? { from: oldest } : {})
        if (mine === run) insert(() => dispatch({ type: 'snapshot.loaded', snapshot }))
      } catch {
        await new Promise((done) => setTimeout(done, started + MIN_FAIL_MS - Date.now()))
        if (mine === run) insert(() => dispatch({ type: 'snapshot.failed' }))
      }
    }

    again.current = () => void load(spaceId, threadId)
    dispatch({ type: 'loading' })
    const unlisten = listenToSpace(spaceId, {
      open: () => void load(spaceId, threadId),
      lost: () => {
        run += 1
        insert(() => dispatch({ type: 'connection.status', status: 'reconnecting' }))
      },
      event: (event) => dispatch({ type: 'event.received', event }),
    })
    return () => {
      run += 1
      again.current = () => {}
      unlisten()
    }
  }, [spaceId, threadId, dispatch, state, insert])
  return useCallback(() => again.current(), [])
}
