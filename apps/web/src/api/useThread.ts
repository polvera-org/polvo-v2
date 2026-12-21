import { useReducer, useRef, useState } from 'react'
import {
  createInitialThreadState,
  getActiveRun,
  threadReducer,
  type ThreadState,
} from './reducer'
import { drafts, useThreadActions } from './useThreadActions'
import { useThreadSync } from './useThreadSync'

export interface UseThreadResult {
  state: ThreadState
  activeRunId: string | undefined
  isSending: boolean
  isCancelling: boolean
  setDraft: (draft: string) => void
  send: (compose: (text: string) => Promise<string>) => Promise<boolean>
  cancel: (runIdOverride?: string) => Promise<boolean>
  clearError: () => void
}

export function useThread(spaceId: string | null, threadId: string | null): UseThreadResult {
  const [state, dispatch] = useReducer(
    threadReducer,
    { spaceId: spaceId ?? '', threadId: threadId ?? '' },
    ({ spaceId: s, threadId: t }) => ({ ...createInitialThreadState(s, t), draft: drafts.get(t) ?? '' }),
  )
  const [isSending, setIsSending] = useState(false)
  const [isCancelling, setIsCancelling] = useState(false)
  const draftRef = useRef(state.draft)
  draftRef.current = state.draft
  const stateRef = useRef(state)
  stateRef.current = state

  useThreadSync(spaceId, threadId, dispatch)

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
    clearError,
  }
}