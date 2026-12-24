import { useCallback, useReducer, useRef, useState } from 'react'
import { getThreadSnapshot } from './client'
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
  send: (text: string, compose: (text: string) => Promise<string>) => Promise<boolean>
  cancel: (runIdOverride?: string) => Promise<boolean>
  clearError: () => void
  /**
   * Loads the messages before the oldest one on the page. `insert` gets the function that puts
   * them on the page, to do something just before and after.
   */
  loadOlder: (insert?: (show: () => void) => void) => Promise<void>
  /** Loads the chat once more, after a load that failed. */
  reload: () => void
}

export function useThread(spaceId: string | null, threadId: string | null): UseThreadResult {
  const [state, dispatch] = useReducer(
    threadReducer,
    { spaceId: spaceId ?? '', threadId: threadId ?? '' },
    ({ spaceId: s, threadId: t }) => ({ ...createInitialThreadState(s, t), draft: drafts.get(t) ?? '' }),
  )
  const [isSending, setIsSending] = useState(false)
  const [isCancelling, setIsCancelling] = useState(false)
  const stateRef = useRef(state)
  stateRef.current = state

  const reload = useThreadSync(spaceId, threadId, dispatch, stateRef)

  const loadOlder = useCallback(
    async (insert: (show: () => void) => void = (show) => show()) => {
      const before = stateRef.current.messages[0]?.id
      if (!spaceId || !threadId || !before || stateRef.current.older === 'loading') return
      dispatch({ type: 'older.loading' })
      try {
        const page = await getThreadSnapshot(spaceId, threadId, { before })
        insert(() => dispatch({ type: 'older.loaded', before, page }))
      } catch {
        dispatch({ type: 'older.failed' })
      }
    },
    [spaceId, threadId],
  )

  const { setDraft, clearError, send, cancel } = useThreadActions({
    spaceId,
    threadId,
    dispatch,
    stateRef,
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
    loadOlder,
    reload,
  }
}