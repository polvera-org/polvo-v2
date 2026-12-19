import { useCallback, useEffect, useReducer, useRef, useState } from 'react'
import {
  cancelRun,
  generateRequestId,
  getThreadSnapshot,
  sendMessage,
} from './client'
import { mapUnknownError } from './errors'
import {
  createInitialLiveThreadState,
  getActiveRun,
  liveThreadReducer,
  type LiveThreadState,
} from './reducer'
import { subscribeSpaceEvents } from './stream'

export interface UseLiveThreadResult {
  state: LiveThreadState
  activeRunId: string | undefined
  isSending: boolean
  isCancelling: boolean
  setDraft: (draft: string) => void
  send: (textOverride?: string) => Promise<boolean>
  cancel: (runIdOverride?: string) => Promise<boolean>
  resync: () => void
  clearError: () => void
}

export function useLiveThread(
  spaceId: string | null,
  threadId: string | null,
): UseLiveThreadResult {
  const [state, dispatch] = useReducer(
    liveThreadReducer,
    { spaceId: spaceId ?? '', threadId: threadId ?? '' },
    ({ spaceId: s, threadId: t }) => createInitialLiveThreadState(s, t),
  )
  const [resyncNonce, setResyncNonce] = useState(0)
  const [isSending, setIsSending] = useState(false)
  const [isCancelling, setIsCancelling] = useState(false)
  const draftRef = useRef(state.draft)
  draftRef.current = state.draft
  const stateRef = useRef(state)
  stateRef.current = state

  const resync = useCallback(() => {
    setResyncNonce((n) => n + 1)
  }, [])

  // Snapshot -> subscribe strictly after snapshot.cursor -> resync on stream.reset / gap.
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
            if (!disposed) {
              dispatch({ type: 'connection.status', status: 'connected' })
            }
          },
          onEvent: (event) => {
            if (disposed) return
            dispatch({ type: 'event.received', event })
          },
          onError: () => {
            if (!disposed) {
              dispatch({ type: 'connection.status', status: 'reconnecting' })
            }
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
  }, [spaceId, threadId, resyncNonce])

  // Trigger a snapshot refetch whenever reducer signals stream.reset or cursor_gap.
  useEffect(() => {
    if (state.needsResync && spaceId && threadId) {
      resync()
    }
  }, [state.needsResync, spaceId, threadId, resync])

  // Resync when browser transitions back online.
  useEffect(() => {
    if (!spaceId || !threadId) return
    const handleOnline = () => {
      resync()
    }
    window.addEventListener('online', handleOnline)
    return () => window.removeEventListener('online', handleOnline)
  }, [spaceId, threadId, resync])

  const setDraft = useCallback((draft: string) => {
    dispatch({ type: 'draft.changed', draft })
  }, [])

  const clearError = useCallback(() => {
    dispatch({ type: 'error.set', error: null })
  }, [])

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
        if (textOverride === undefined) {
          dispatch({ type: 'draft.changed', draft: '' })
        }
        return true
      } catch (err) {
        dispatch({ type: 'error.set', error: mapUnknownError(err) })
        return false
      } finally {
        setIsSending(false)
      }
    },
    [spaceId, threadId, isSending],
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
    [spaceId, isCancelling],
  )

  return {
    state,
    activeRunId: getActiveRun(state)?.id,
    isSending,
    isCancelling,
    setDraft,
    send,
    cancel,
    resync,
    clearError,
  }
}
