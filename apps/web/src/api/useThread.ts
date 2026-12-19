import { useCallback, useReducer, useRef, useState } from 'react'
import {
  createInitialThreadState,
  getActiveRun,
  threadReducer,
  type ThreadState,
} from './reducer'
import { useThreadActions } from './useThreadActions'
import {
  useThreadOnlineResync,
  useThreadResync,
  useThreadSync,
} from './useThreadSync'

export interface UseThreadResult {
  state: ThreadState
  activeRunId: string | undefined
  isSending: boolean
  isCancelling: boolean
  setDraft: (draft: string) => void
  send: (textOverride?: string) => Promise<boolean>
  cancel: (runIdOverride?: string) => Promise<boolean>
  resync: () => void
  clearError: () => void
}

export function useThread(spaceId: string | null, threadId: string | null): UseThreadResult {
  const [state, dispatch] = useReducer(
    threadReducer,
    { spaceId: spaceId ?? '', threadId: threadId ?? '' },
    ({ spaceId: s, threadId: t }) => createInitialThreadState(s, t),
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

  useThreadSync(spaceId, threadId, resyncNonce, dispatch)
  useThreadResync(state.needsResync, spaceId, threadId, resync)
  useThreadOnlineResync(spaceId, threadId, resync)

  const { setDraft, clearError, send, cancel } = useThreadActions({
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