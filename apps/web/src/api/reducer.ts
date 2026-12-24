import type { MappedApiError } from './errors'
import type { FileSyncRecord } from './fileSyncTypes'
import { applyThreadEventKind } from './threadEvents'
import type {
  EventEnvelope,
  MessageRecord,
  QueuedMessage,
  RunRecord,
  ThreadInfo,
  ThreadSnapshot,
  ToolRecord,
} from './types'

export type ConnectionStatus = 'idle' | 'loading' | 'connected' | 'reconnecting' | 'error'

/** The messages before the loaded ones: there are none, some, some on their way, or some that did not come. */
export type OlderMessages = 'none' | 'more' | 'loading' | 'failed'

export interface ThreadState {
  spaceId: string
  threadId: string
  /** The last event that the loaded snapshot includes. */
  cursor: number
  /** Events that arrive while the snapshot loads, or null when there is nothing to wait for. */
  held: EventEnvelope[] | null
  thread: ThreadInfo | null
  /** The last messages of the thread. A reader who scrolls up gets the ones before. */
  messages: MessageRecord[]
  older: OlderMessages
  /** The thread holds text from outside Polvo, maybe in a message that is not here. True until a load says it does not. */
  outside: boolean
  runs: RunRecord[]
  tools: ToolRecord[]
  fileSyncs: FileSyncRecord[]
  /** What the owner sent while the agent worked. It is on the server, which sends it. */
  queued: QueuedMessage[]
  /** The event that `queued` is from. An older `queue.changed` can arrive after a newer one. */
  queuedAt: number
  contextSummary: ThreadSnapshot['context_summary']
  draft: string
  status: ConnectionStatus
  /** Why something that the owner did failed. A load that fails is the status `error`. */
  error: MappedApiError | null
}

export type ThreadAction =
  | { type: 'loading' }
  | { type: 'snapshot.loaded'; snapshot: ThreadSnapshot }
  | { type: 'snapshot.failed' }
  | { type: 'older.loading' }
  /** The messages before the one with the id `before`. */
  | { type: 'older.loaded'; before: string; page: ThreadSnapshot }
  | { type: 'older.failed' }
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
    older: 'none',
    outside: true,
    runs: [],
    tools: [],
    fileSyncs: [],
    queued: [],
    queuedAt: 0,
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
        // After a load that failed, the owner asked for this one: the connection is there.
        status: state.thread && state.status !== 'error' ? 'reconnecting' : 'loading',
        held: [],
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
        older: state.older === 'loading' ? 'loading' : snapshot.has_older ? 'more' : 'none',
        outside: snapshot.outside ?? false,
        runs: snapshot.runs,
        tools: snapshot.tools,
        fileSyncs: snapshot.file_syncs ?? [],
        queued: snapshot.queued ?? [],
        queuedAt: snapshot.cursor,
        contextSummary: snapshot.context_summary,
        status: 'connected',
        error: null,
      }
      return (state.held ?? []).reduce(applyThreadEvent, loaded)
    }

    // Events then apply to what the chat shows, as they arrive. One from outside can be among those that were missed.
    case 'snapshot.failed': {
      const failed: ThreadState = { ...state, held: null, outside: true, status: 'error' }
      return (state.held ?? []).reduce(applyThreadEvent, failed)
    }

    case 'older.loading':
      return { ...state, older: 'loading' }

    case 'older.failed':
      return { ...state, older: 'failed' }

    case 'older.loaded': {
      const { page } = action
      // The chat was loaded again meanwhile and starts elsewhere.
      if (state.messages[0]?.id !== action.before) {
        return state.older === 'loading' ? { ...state, older: 'more' } : state
      }
      // A run can last from these messages into the loaded ones. The loaded one is newer.
      const runs = new Set(state.runs.map((run) => run.id))
      const tools = new Set(state.tools.map((tool) => tool.tool_call_id))
      return {
        ...state,
        messages: [...page.messages, ...state.messages],
        runs: [...page.runs.filter((run) => !runs.has(run.id)), ...state.runs],
        tools: [...page.tools.filter((tool) => !tools.has(tool.tool_call_id)), ...state.tools],
        fileSyncs: [...(page.file_syncs ?? []), ...state.fileSyncs],
        older: page.has_older ? 'more' : 'none',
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

