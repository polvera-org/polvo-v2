import type { MappedApiError } from './errors'
import type { FileSyncRecord } from './fileSyncTypes'
import { applyThreadEventKind } from './reducer-thread-events'
import type {
  EventEnvelope,
  MessageRecord,
  RunRecord,
  StreamResetData,
  ThreadInfo,
  ThreadSnapshot,
  ToolRecord,
} from './types'

export type ConnectionStatus = 'idle' | 'loading' | 'connected' | 'reconnecting' | 'error'

export interface ThreadState {
  spaceId: string
  threadId: string
  cursor: number
  thread: ThreadInfo | null
  messages: MessageRecord[]
  runs: RunRecord[]
  tools: ToolRecord[]
  fileSyncs: FileSyncRecord[]
  contextSummary: ThreadSnapshot['context_summary']
  draft: string
  status: ConnectionStatus
  needsResync: boolean
  resyncReason: string | null
  error: MappedApiError | null
}

export type ThreadAction =
  | { type: 'loading' }
  | { type: 'snapshot.loaded'; snapshot: ThreadSnapshot }
  | { type: 'event.received'; event: EventEnvelope }
  | { type: 'draft.changed'; draft: string }
  | { type: 'connection.status'; status: ConnectionStatus }
  | { type: 'resync.requested'; reason: string }
  | { type: 'error.set'; error: MappedApiError | null }
  | { type: 'run.cancelling'; runId: string }

export function createInitialThreadState(spaceId: string, threadId: string): ThreadState {
  return {
    spaceId,
    threadId,
    cursor: 0,
    thread: null,
    messages: [],
    runs: [],
    tools: [],
    fileSyncs: [],
    contextSummary: undefined,
    draft: '',
    status: 'idle',
    needsResync: false,
    resyncReason: null,
    error: null,
  }
}

export function applyThreadEvent(state: ThreadState, event: EventEnvelope): ThreadState {
  // Ignore events from other spaces.
  if (event.space_id !== state.spaceId) return state

  // stream.reset always triggers a snapshot refetch while preserving the unsent draft.
  if (event.kind === 'stream.reset') {
    const data = event.data as Partial<StreamResetData> | undefined
    return {
      ...state,
      status: 'reconnecting',
      needsResync: true,
      resyncReason: data?.reason ?? 'stream_reset',
    }
  }

  // Deduplicate by (space_id, cursor): never replay or apply cursor <= high-water mark.
  if (event.cursor <= state.cursor) return state

  // Detect cursor gaps (when we already have a synced snapshot cursor).
  // Advance nothing; request a snapshot refetch while preserving the unsent draft.
  if (state.thread !== null && event.cursor > state.cursor + 1) {
    return {
      ...state,
      status: 'reconnecting',
      needsResync: true,
      resyncReason: 'cursor_gap',
    }
  }

  const nextBase: ThreadState = {
    ...state,
    cursor: event.cursor,
    status: 'connected',
  }

  // Events for other threads in the same space still advance our space cursor,
  // but do not mutate this thread's messages/runs/tools.
  if (event.thread_id && event.thread_id !== state.threadId) {
    return nextBase
  }

  return applyThreadEventKind(state, nextBase, event)
}

export function threadReducer(
  state: ThreadState,
  action: ThreadAction,
): ThreadState {
  switch (action.type) {
    case 'loading':
      return {
        ...state,
        status: state.thread ? 'reconnecting' : 'loading',
        error: null,
      }

    case 'snapshot.loaded': {
      const { snapshot } = action
      if (snapshot.space_id !== state.spaceId || snapshot.thread.id !== state.threadId) {
        return state
      }
      return {
        ...state,
        cursor: snapshot.cursor,
        thread: snapshot.thread,
        messages: snapshot.messages,
        runs: snapshot.runs,
        tools: snapshot.tools,
        fileSyncs: snapshot.file_syncs ?? [],
        contextSummary: snapshot.context_summary,
        // Explicitly preserve the unsent draft across snapshot refetches / stream resets.
        draft: state.draft,
        status: 'connected',
        needsResync: false,
        resyncReason: null,
        error: null,
      }
    }

    case 'event.received':
      return applyThreadEvent(state, action.event)

    case 'draft.changed':
      return {
        ...state,
        draft: action.draft,
      }

    case 'connection.status':
      return {
        ...state,
        status: action.status,
      }

    case 'resync.requested':
      return {
        ...state,
        status: 'reconnecting',
        needsResync: true,
        resyncReason: action.reason,
      }

    case 'error.set':
      return {
        ...state,
        error: action.error,
      }

    case 'run.cancelling':
      return {
        ...state,
        runs: state.runs.map((r) =>
          r.id === action.runId && !r.outcome ? { ...r, status: 'cancelling' } : r,
        ),
      }
  }
}

export function isRunRecordActive(run: RunRecord): boolean {
  return (
    !run.outcome &&
    (run.status === 'queued' || run.status === 'running' || run.status === 'cancelling')
  )
}

export function getActiveRun(state: ThreadState): RunRecord | undefined {
  for (let i = state.runs.length - 1; i >= 0; i -= 1) {
    if (isRunRecordActive(state.runs[i])) return state.runs[i]
  }
  return undefined
}

export function getLatestRun(state: ThreadState): RunRecord | undefined {
  return state.runs.at(-1)
}
