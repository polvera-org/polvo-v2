import { useCallback, useReducer, useRef, useState } from 'react'
import {
  createInitialLiveThreadState,
  getActiveRun,
  liveThreadReducer,
  type LiveThreadState,
} from './reducer'
import { useLiveThreadActions } from './useLiveThreadActions'
import {
  useLiveThreadOnlineResync,
  useLiveThreadResync,
  useLiveThreadSync,
} from './useLiveThreadSync'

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

export function useLiveThread(spaceId: string | null, threadId: string | null): UseLiveThreadResult {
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

  useLiveThreadSync(spaceId, threadId, resyncNonce, dispatch)
  useLiveThreadResync(state.needsResync, spaceId, threadId, resync)
  useLiveThreadOnlineResync(spaceId, threadId, resync)

  const { setDraft, clearError, send, cancel } = useLiveThreadActions({
    spaceId,
    threadId,
    dispatch,
    stateRef,
    draftRef,
    isSending,
    setIsSending,
    isCancelling,
    setIsCancelling,
  })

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