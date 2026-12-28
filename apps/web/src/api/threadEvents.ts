import type { AgentFilesSyncedData } from './fileSyncTypes'
import type { ThreadState } from './reducer'
import type {
  EventEnvelope,
  MessageCompletedData,
  MessageCreatedData,
  MessageDeltaData,
  MessageRecord,
  QueueChangedData,
  RunFinishedData,
  RunQueuedData,
  RunRecord,
  RunStartedData,
  RunUsageData,
  ToolFinishedData,
  ToolRecord,
  ToolStartedData,
} from './types'

/** Applies one event to the thread it belongs to. */
export function applyThreadEventKind(state: ThreadState, event: EventEnvelope): ThreadState {
  switch (event.kind) {
    case 'message.created': {
      const data = event.data as MessageCreatedData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = event.created_at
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
            from_thread_id: data.from_thread_id ?? undefined,
            step_outcome: data.step_outcome ?? undefined,
            source: data.source ?? undefined,
            text: data.text,
            status: data.status,
            created_at: ts,
            updated_at: ts,
          }
      return { ...state, messages: upsertMessage(state.messages, msg) }
    }
    case 'message.delta': {
      const data = event.data as MessageDeltaData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = event.created_at
      const msg: MessageRecord = existing
        ? { ...existing, text: existing.text + data.text, status: 'streaming', updated_at: ts }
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
      return { ...state, messages: upsertMessage(state.messages, msg) }
    }
    case 'message.completed': {
      const data = event.data as MessageCompletedData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = event.created_at
      const msg: MessageRecord = existing
        ? { ...existing, text: data.text, status: 'completed', updated_at: ts }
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
      return { ...state, messages: upsertMessage(state.messages, msg) }
    }
    case 'run.queued': {
      const data = event.data as RunQueuedData
      const existing = state.runs.find((r) => r.id === data.run_id)
      const ts = event.created_at
      const run: RunRecord = existing
        ? { ...existing, status: 'queued', user_message_id: data.user_message_id, task: data.task ?? existing.task }
        : {
            id: data.run_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            agent_id: state.thread?.agent_id ?? '',
            user_message_id: data.user_message_id,
            status: 'queued',
            created_at: ts,
            task: data.task,
          }
      return { ...state, runs: upsertRun(state.runs, run) }
    }
    case 'run.started': {
      const data = event.data as RunStartedData
      const runId = data.run_id ?? event.run_id
      if (!runId) return state
      const existing = state.runs.find((r) => r.id === runId)
      const ts = event.created_at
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
      return { ...state, runs: upsertRun(state.runs, run) }
    }
    case 'run.usage': {
      const data = event.data as RunUsageData
      if (!event.run_id) return state
      const existing = state.runs.find((r) => r.id === event.run_id)
      if (!existing) return state
      return {
        ...state,
        runs: upsertRun(state.runs, {
          ...existing,
          input_tokens: data.input_tokens,
          output_tokens: data.output_tokens,
        }),
      }
    }
    case 'run.finished': {
      const data = event.data as RunFinishedData
      if (!event.run_id) return state
      const existing = state.runs.find((r) => r.id === event.run_id)
      const ts = event.created_at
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
      return { ...state, runs: upsertRun(state.runs, run) }
    }
    case 'tool.started': {
      const data = event.data as ToolStartedData
      const existing = state.tools.find((t) => t.tool_call_id === data.tool_call_id)
      // The rest of an input can arrive after the call started.
      const tool: ToolRecord = existing
        ? { ...existing, input: data.input }
        : {
            tool_call_id: data.tool_call_id,
            run_id: event.run_id ?? '',
            name: data.name,
            input: data.input,
            started_at: event.created_at,
          }
      return { ...state, tools: upsertTool(state.tools, tool) }
    }
    case 'tool.finished': {
      const data = event.data as ToolFinishedData
      const existing = state.tools.find((t) => t.tool_call_id === data.tool_call_id)
      if (!existing) return state
      const tool: ToolRecord = {
        ...existing,
        output: data.output,
        is_error: data.is_error,
        images: data.images,
        finished_at: event.created_at,
      }
      return { ...state, tools: upsertTool(state.tools, tool) }
    }
    case 'queue.changed':
      // Each one carries all that waits, so only the newest counts.
      if (event.cursor <= state.queuedAt) return state
      return { ...state, queued: (event.data as QueueChangedData).queued, queuedAt: event.cursor }
    case 'agent_files.synced': {
      const data = event.data as AgentFilesSyncedData
      const sync = { run_id: event.run_id ?? '', agent_id: data.agent_id, items: data.items }
      return { ...state, fileSyncs: [...state.fileSyncs, sync] }
    }
    default:
      return state
  }
}

function upsert<T>(list: T[], next: T, isSame: (item: T) => boolean): T[] {
  return list.some(isSame) ? list.map((item) => (isSame(item) ? next : item)) : [...list, next]
}

const upsertMessage = (messages: MessageRecord[], next: MessageRecord) =>
  upsert(messages, next, (m) => m.id === next.id)
const upsertRun = (runs: RunRecord[], next: RunRecord) => upsert(runs, next, (r) => r.id === next.id)
const upsertTool = (tools: ToolRecord[], next: ToolRecord) =>
  upsert(tools, next, (t) => t.tool_call_id === next.tool_call_id)
