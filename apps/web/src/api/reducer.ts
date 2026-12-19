import type { MappedApiError } from './errors'
import type {
  EventEnvelope,
  MessageCompletedData,
  MessageCreatedData,
  MessageDeltaData,
  MessageRecord,
  RunFinishedData,
  RunQueuedData,
  RunRecord,
  RunStartedData,
  RunUsageData,
  StreamResetData,
  ThreadInfo,
  ThreadSnapshot,
  ToolFinishedData,
  ToolRecord,
  ToolStartedData,
} from './types'

export type LiveConnectionStatus = 'idle' | 'loading' | 'connected' | 'reconnecting' | 'error'

export interface LiveThreadState {
  spaceId: string
  threadId: string
  cursor: number
  thread: ThreadInfo | null
  messages: MessageRecord[]
  runs: RunRecord[]
  tools: ToolRecord[]
  draft: string
  status: LiveConnectionStatus
  needsResync: boolean
  resyncReason: string | null
  error: MappedApiError | null
}

export type LiveThreadAction =
  | { type: 'loading' }
  | { type: 'snapshot.loaded'; snapshot: ThreadSnapshot }
  | { type: 'event.received'; event: EventEnvelope }
  | { type: 'draft.changed'; draft: string }
  | { type: 'connection.status'; status: LiveConnectionStatus }
  | { type: 'resync.requested'; reason: string }
  | { type: 'error.set'; error: MappedApiError | null }
  | { type: 'run.cancelling'; runId: string }

export function createInitialLiveThreadState(spaceId: string, threadId: string): LiveThreadState {
  return {
    spaceId,
    threadId,
    cursor: 0,
    thread: null,
    messages: [],
    runs: [],
    tools: [],
    draft: '',
    status: 'idle',
    needsResync: false,
    resyncReason: null,
    error: null,
  }
}

function nowIso(): string {
  return new Date().toISOString()
}

function upsertMessage(messages: MessageRecord[], next: MessageRecord): MessageRecord[] {
  const index = messages.findIndex((m) => m.id === next.id)
  if (index === -1) return [...messages, next]
  const updated = messages.slice()
  updated[index] = next
  return updated
}

function upsertRun(runs: RunRecord[], next: RunRecord): RunRecord[] {
  const index = runs.findIndex((r) => r.id === next.id)
  if (index === -1) return [...runs, next]
  const updated = runs.slice()
  updated[index] = next
  return updated
}

function upsertTool(tools: ToolRecord[], next: ToolRecord): ToolRecord[] {
  const index = tools.findIndex((t) => t.tool_call_id === next.tool_call_id)
  if (index === -1) return [...tools, next]
  const updated = tools.slice()
  updated[index] = next
  return updated
}

export function applyThreadEvent(state: LiveThreadState, event: EventEnvelope): LiveThreadState {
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

  const nextBase: LiveThreadState = {
    ...state,
    cursor: event.cursor,
    status: 'connected',
  }

  // Events for other threads in the same space still advance our space cursor,
  // but do not mutate this thread's messages/runs/tools.
  if (event.thread_id && event.thread_id !== state.threadId) {
    return nextBase
  }

  switch (event.kind) {
    case 'message.created': {
      const data = event.data as MessageCreatedData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = nowIso()
      const msg: MessageRecord = existing
        ? {
            ...existing,
            run_id: event.run_id ?? existing.run_id,
            text: data.text,
            status: data.status,
            updated_at: ts,
          }
        : {
            id: data.message_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            run_id: event.run_id,
            role: data.role,
            text: data.text,
            status: data.status,
            created_at: ts,
            updated_at: ts,
          }
      return {
        ...nextBase,
        messages: upsertMessage(state.messages, msg),
      }
    }

    case 'message.delta': {
      const data = event.data as MessageDeltaData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = nowIso()
      const msg: MessageRecord = existing
        ? {
            ...existing,
            text: existing.text + data.text,
            status: 'streaming',
            updated_at: ts,
          }
        : {
            id: data.message_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            run_id: event.run_id,
            role: 'assistant',
            text: data.text,
            status: 'streaming',
            created_at: ts,
            updated_at: ts,
          }
      return {
        ...nextBase,
        messages: upsertMessage(state.messages, msg),
      }
    }

    case 'message.completed': {
      const data = event.data as MessageCompletedData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = nowIso()
      const msg: MessageRecord = existing
        ? {
            ...existing,
            text: data.text,
            status: 'completed',
            updated_at: ts,
          }
        : {
            id: data.message_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            run_id: event.run_id,
            role: 'assistant',
            text: data.text,
            status: 'completed',
            created_at: ts,
            updated_at: ts,
          }
      return {
        ...nextBase,
        messages: upsertMessage(state.messages, msg),
      }
    }

    case 'run.queued': {
      const data = event.data as RunQueuedData
      const existing = state.runs.find((r) => r.id === data.run_id)
      const ts = nowIso()
      const run: RunRecord = existing
        ? {
            ...existing,
            status: 'queued',
            user_message_id: data.user_message_id,
          }
        : {
            id: data.run_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            agent_id: state.thread?.agent_id ?? '',
            user_message_id: data.user_message_id,
            status: 'queued',
            created_at: ts,
          }
      return {
        ...nextBase,
        runs: upsertRun(state.runs, run),
      }
    }

    case 'run.started': {
      const data = event.data as RunStartedData
      const runId = data.run_id ?? event.run_id
      if (!runId) return nextBase
      const existing = state.runs.find((r) => r.id === runId)
      const ts = nowIso()
      const run: RunRecord = existing
        ? {
            ...existing,
            status: existing.status === 'cancelling' ? 'cancelling' : 'running',
            started_at: existing.started_at ?? ts,
          }
        : {
            id: runId,
            space_id: event.space_id,
            thread_id: event.thread_id,
            agent_id: state.thread?.agent_id ?? '',
            user_message_id: '',
            status: 'running',
            created_at: ts,
            started_at: ts,
          }
      return {
        ...nextBase,
        runs: upsertRun(state.runs, run),
      }
    }

    case 'run.usage': {
      const data = event.data as RunUsageData
      if (!event.run_id) return nextBase
      const existing = state.runs.find((r) => r.id === event.run_id)
      if (!existing) return nextBase
      return {
        ...nextBase,
        runs: upsertRun(state.runs, {
          ...existing,
          input_tokens: data.input_tokens,
          output_tokens: data.output_tokens,
        }),
      }
    }

    case 'run.finished': {
      const data = event.data as RunFinishedData
      if (!event.run_id) return nextBase
      const existing = state.runs.find((r) => r.id === event.run_id)
      const ts = nowIso()
      const run: RunRecord = existing
        ? {
            ...existing,
            status: data.outcome,
            outcome: data.outcome,
            error: data.error,
            finished_at: ts,
          }
        : {
            id: event.run_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            agent_id: state.thread?.agent_id ?? '',
            user_message_id: '',
            status: data.outcome,
            outcome: data.outcome,
            error: data.error,
            created_at: ts,
            finished_at: ts,
          }
      return {
        ...nextBase,
        runs: upsertRun(state.runs, run),
      }
    }

    case 'tool.started': {
      const data = event.data as ToolStartedData
      const tool: ToolRecord = {
        tool_call_id: data.tool_call_id,
        run_id: event.run_id ?? '',
        name: data.name,
        status: 'running',
        summary: data.summary,
      }
      return {
        ...nextBase,
        tools: upsertTool(state.tools, tool),
      }
    }

    case 'tool.finished': {
      const data = event.data as ToolFinishedData
      const existing = state.tools.find((t) => t.tool_call_id === data.tool_call_id)
      const tool: ToolRecord = existing
        ? {
            ...existing,
            status: 'finished',
            is_error: data.is_error,
            summary: data.summary,
          }
        : {
            tool_call_id: data.tool_call_id,
            run_id: event.run_id ?? '',
            name: 'tool',
            status: 'finished',
            is_error: data.is_error,
            summary: data.summary,
          }
      return {
        ...nextBase,
        tools: upsertTool(state.tools, tool),
      }
    }

    default:
      return nextBase
  }
}

export function liveThreadReducer(
  state: LiveThreadState,
  action: LiveThreadAction,
): LiveThreadState {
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

export function getActiveRun(state: LiveThreadState): RunRecord | undefined {
  for (let i = state.runs.length - 1; i >= 0; i -= 1) {
    if (isRunRecordActive(state.runs[i])) return state.runs[i]
  }
  return undefined
}

export function getLatestRun(state: LiveThreadState): RunRecord | undefined {
  return state.runs.at(-1)
}
