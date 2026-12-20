import { useEffect, type Dispatch } from 'react'
import { getThreadSnapshot } from './client'
import { mapUnknownError } from './errors'
import type { ThreadAction } from './reducer'
import { listenToSpace } from './stream'

/** Loads the thread each time the stream opens. The reducer holds events until the snapshot is there. */
export function useThreadSync(
  spaceId: string | null,
  threadId: string | null,
  dispatch: Dispatch<ThreadAction>,
) {
  useEffect(() => {
    if (!spaceId || !threadId) return
    // Numbers the loads, so that only the answer to the last one counts.
    let run = 0

    async function load(space: string, thread: string) {
      const mine = ++run
      dispatch({ type: 'loading' })
      try {
        const snapshot = await getThreadSnapshot(space, thread)
        if (mine === run) dispatch({ type: 'snapshot.loaded', snapshot })
      } catch (err) {
        if (mine !== run) return
        dispatch({ type: 'connection.status', status: 'error' })
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
      }
    }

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
      unlisten()
    }
  }, [spaceId, threadId, dispatch])
}
