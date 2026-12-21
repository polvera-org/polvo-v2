import { useCallback, type Dispatch, type MutableRefObject } from 'react'
import { cancelRun, generateRequestId, sendMessage } from './client'
import { mapUnknownError } from './errors'
import { getActiveRun, type ThreadAction, type ThreadState } from './reducer'

/** Unsent text by thread, kept while its chat is not on screen. */
export const drafts = new Map<string, string>()

export function useThreadActions({
  spaceId,
  threadId,
  dispatch,
  stateRef,
  draftRef,
  isSending,
  setIsSending,
  isCancelling,
  setIsCancelling,
}: {
  spaceId: string | null
  threadId: string | null
  dispatch: Dispatch<ThreadAction>
  stateRef: MutableRefObject<ThreadState>
  draftRef: MutableRefObject<string>
  isSending: boolean
  setIsSending: (v: boolean) => void
  isCancelling: boolean
  setIsCancelling: (v: boolean) => void
}) {
  const setDraft = useCallback((draft: string) => {
    if (threadId) drafts.set(threadId, draft)
    dispatch({ type: 'draft.changed', draft })
  }, [dispatch, threadId])

  const clearError = useCallback(() => {
    dispatch({ type: 'error.set', error: null })
  }, [dispatch])

  const send = useCallback(
    /** Sends what `compose` makes of the draft. If that fails, nothing is sent. */
    async (compose: (text: string) => Promise<string>): Promise<boolean> => {
      if (!spaceId || !threadId) return false
      if (isSending || getActiveRun(stateRef.current)) return false

      setIsSending(true)
      dispatch({ type: 'error.set', error: null })
      const requestId = generateRequestId()

      try {
        await sendMessage(spaceId, threadId, await compose(draftRef.current.trim()), requestId)
        setDraft('')
        return true
      } catch (err) {
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
        return false
      } finally {
        setIsSending(false)
      }
    },
    [spaceId, threadId, isSending, dispatch, setDraft, draftRef, stateRef, setIsSending],
  )

  const cancel = useCallback(
    async (runIdOverride?: string): Promise<boolean> => {
      if (!spaceId || isCancelling) return false
      const activeRun = getActiveRun(stateRef.current)
      const targetRunId = runIdOverride ?? activeRun?.id
      if (!targetRunId) return false

      setIsCancelling(true)
      dispatch({ type: 'run.cancelling', runId: targetRunId })
      dispatch({ type: 'error.set', error: null })
      const requestId = generateRequestId()

      try {
        await cancelRun(spaceId, targetRunId, requestId)
        return true
      } catch (err) {
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
        return false
      } finally {
        setIsCancelling(false)
      }
    },
    [spaceId, isCancelling, dispatch, stateRef, setIsCancelling],
  )

  return { setDraft, clearError, send, cancel }
}