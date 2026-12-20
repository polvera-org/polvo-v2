import type { MappedApiError } from './errors'
import type { FileSyncRecord } from './fileSyncTypes'
import { applyThreadEventKind } from './threadEvents'
import type {
  EventEnvelope,
  MessageRecord,
  RunRecord,
  ThreadInfo,
  ThreadSnapshot,
  ToolRecord,
} from './types'

export type ConnectionStatus = 'idle' | 'loading' | 'connected' | 'reconnecting' | 'error'

export interface ThreadState {
  spaceId: string
  threadId: string
  /** The last event that the loaded snapshot includes. */
  cursor: number
  /** Events that arrive while the snapshot loads, or null when there is nothing to wait for. */
  held: EventEnvelope[] | null
  thread: ThreadInfo | null
  messages: MessageRecord[]
  runs: RunRecord[]
  tools: ToolRecord[]
  fileSyncs: FileSyncRecord[]
  contextSummary: ThreadSnapshot['context_summary']
  draft: string
  status: ConnectionStatus
  error: MappedApiError | null
}

export type ThreadAction =
  | { type: 'loading' }
  | { type: 'snapshot.loaded'; snapshot: ThreadSnapshot }
  | { type: 'snapshot.failed'; error: MappedApiError }
  | { type: 'event.received'; event: EventEnvelope }
  | { type: 'draft.changed'; draft: string }
  | { type: 'connection.status'; status: ConnectionStatus }
  | { type: 'error.set'; error: MappedApiError | null }
  | { type: 'run.cancelling'; runId: string }

export function createInitialThreadState(spaceId: string, threadId: string): ThreadState {
  return {
    spaceId,
    threadId,
    cursor: 0,
    held: null,
    thread: null,
    messages: [],
    runs: [],
    tools: [],
    fileSyncs: [],
    contextSummary: undefined,
    draft: '',
    status: 'idle',
    error: null,
  }
}

export function applyThreadEvent(state: ThreadState, event: EventEnvelope): ThreadState {
  if (event.space_id !== state.spaceId || event.thread_id !== state.threadId) return state
  if (state.held) return { ...state, held: [...state.held, event] }
  if (event.cursor <= state.cursor) return state
  return applyThreadEventKind(state, event)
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
        held: [],
        error: null,
      }

    case 'snapshot.loaded': {
      const { snapshot } = action
      if (snapshot.space_id !== state.spaceId || snapshot.thread.id !== state.threadId) {
        return state
      }
      const loaded: ThreadState = {
        ...state,
        cursor: snapshot.cursor,
        held: null,
        thread: snapshot.thread,
        messages: snapshot.messages,
        runs: snapshot.runs,
        tools: snapshot.tools,
        fileSyncs: snapshot.file_syncs ?? [],
        contextSummary: snapshot.context_summary,
        status: 'connected',
        error: null,
      }
      return (state.held ?? []).reduce(applyThreadEvent, loaded)
    }

    // Events then apply to what the chat shows, as they arrive.
    case 'snapshot.failed': {
      const failed: ThreadState = { ...state, held: null, status: 'error', error: action.error }
      return (state.held ?? []).reduce(applyThreadEvent, failed)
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

