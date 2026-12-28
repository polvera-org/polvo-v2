import { useCallback, type Dispatch, type MutableRefObject } from 'react'
import { cancelRun, generateRequestId, removeQueued, sendMessage, sendQueueNow } from './client'
import { keepChatDraft } from './chatDrafts'
import { mapUnknownError } from './errors'
import { getActiveRun, type ThreadAction, type ThreadState } from './reducer'
import type { QueuedMessage } from './types'

export function useThreadActions({
  spaceId,
  threadId,
  dispatch,
  stateRef,
  isSending,
  setIsSending,
  isCancelling,
  setIsCancelling,
}: {
  spaceId: string | null
  threadId: string | null
  dispatch: Dispatch<ThreadAction>
  stateRef: MutableRefObject<ThreadState>
  isSending: boolean
  setIsSending: (v: boolean) => void
  isCancelling: boolean
  setIsCancelling: (v: boolean) => void
}) {
  const setDraft = useCallback((draft: string) => {
    if (threadId) keepChatDraft(threadId, draft)
    dispatch({ type: 'draft.changed', draft })
  }, [dispatch, threadId])

  const clearError = useCallback(() => {
    dispatch({ type: 'error.set', error: null })
  }, [dispatch])

  const send = useCallback(
    /**
     * Sends what `compose` makes of `text`. If that fails, nothing is sent.
     * The server keeps the message for later when the agent works: the page does not decide that.
     */
    async (text: string, compose: (text: string) => Promise<string>): Promise<boolean> => {
      if (!spaceId || !threadId) return false
      if (isSending) return false

      setIsSending(true)
      dispatch({ type: 'error.set', error: null })
      const requestId = generateRequestId()

      try {
        await sendMessage(spaceId, threadId, await compose(text), requestId)
        return true
      } catch (err) {
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
        return false
      } finally {
        setIsSending(false)
      }
    },
    [spaceId, threadId, isSending, dispatch, setIsSending],
  )

  const sendQueued = useCallback(
    /** Sends all that waits now, with what `compose` makes as its last message. The agent is stopped first. */
    async (compose?: () => Promise<string>): Promise<boolean> => {
      if (!spaceId || !threadId || isSending) return false
      setIsSending(true)
      dispatch({ type: 'error.set', error: null })
      try {
        await sendQueueNow(spaceId, threadId, await compose?.())
        return true
      } catch (err) {
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
        return false
      } finally {
        setIsSending(false)
      }
    },
    [spaceId, threadId, isSending, dispatch, setIsSending],
  )

  const takeQueued = useCallback(
    /** Takes a waiting message out and gives it back, or nothing if it was just sent. */
    async (id: string): Promise<QueuedMessage | null> => {
      if (!spaceId || !threadId) return null
      dispatch({ type: 'error.set', error: null })
      try {
        return await removeQueued(spaceId, threadId, id)
      } catch (err) {
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
        return null
      }
    },
    [spaceId, threadId, dispatch],
  )

  const cancel = useCallback(
    async (runIdOverride?: string): Promise<boolean> => {
      if (!spaceId || isCancelling) return false
      const activeRun = getActiveRun(stateRef.current)
      const targetRunId = runIdOverride ?? activeRun?.id
      if (!targetRunId) return false

      setIsCancelling(true)
      dispatch({ type: 'error.set', error: null })
      const requestId = generateRequestId()

      try {
        await cancelRun(spaceId, targetRunId, requestId)
        // Only now: a request that fails leaves the run as it was, and Stop with it.
        dispatch({ type: 'run.cancelling', runId: targetRunId })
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

  return { setDraft, clearError, send, sendQueued, takeQueued, cancel }
}