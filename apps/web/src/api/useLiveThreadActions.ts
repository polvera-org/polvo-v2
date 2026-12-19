import { useCallback, type Dispatch, type MutableRefObject } from 'react'
import { cancelRun, generateRequestId, sendMessage } from './client'
import { mapUnknownError } from './errors'
import { getActiveRun, type LiveThreadAction, type LiveThreadState } from './reducer'

export function useLiveThreadActions({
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
  dispatch: Dispatch<LiveThreadAction>
  stateRef: MutableRefObject<LiveThreadState>
  draftRef: MutableRefObject<string>
  isSending: boolean
  setIsSending: (v: boolean) => void
  isCancelling: boolean
  setIsCancelling: (v: boolean) => void
}) {
  const setDraft = useCallback((draft: string) => {
    dispatch({ type: 'draft.changed', draft })
  }, [dispatch])

  const clearError = useCallback(() => {
    dispatch({ type: 'error.set', error: null })
  }, [dispatch])

  const send = useCallback(
    async (textOverride?: string): Promise<boolean> => {
      if (!spaceId || !threadId) return false
      const text = (textOverride ?? draftRef.current).trim()
      if (!text || isSending || getActiveRun(stateRef.current)) return false

      setIsSending(true)
      dispatch({ type: 'error.set', error: null })
      const requestId = generateRequestId()

      try {
        await sendMessage(spaceId, threadId, text, requestId)
        if (textOverride === undefined) dispatch({ type: 'draft.changed', draft: '' })
        return true
      } catch (err) {
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
        return false
      } finally {
        setIsSending(false)
      }
    },
    [spaceId, threadId, isSending, dispatch, draftRef, stateRef, setIsSending],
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