import type { AgentFilesSyncedData } from './fileSyncTypes'
import type { ThreadState } from './reducer'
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
  ToolFinishedData,
  ToolRecord,
  ToolStartedData,
} from './types'

/** Applies one event to the thread it belongs to. Unknown kinds only move the cursor in `nextBase`. */
export function applyThreadEventKind(
  state: ThreadState,
  nextBase: ThreadState,
  event: EventEnvelope,
): ThreadState {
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
      return { ...nextBase, messages: upsertMessage(state.messages, msg) }
    }
    case 'message.delta': {
      const data = event.data as MessageDeltaData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = nowIso()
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
      return { ...nextBase, messages: upsertMessage(state.messages, msg) }
    }
    case 'message.completed': {
      const data = event.data as MessageCompletedData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = nowIso()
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
      return { ...nextBase, messages: upsertMessage(state.messages, msg) }
    }
    case 'run.queued': {
      const data = event.data as RunQueuedData
      const existing = state.runs.find((r) => r.id === data.run_id)
      const ts = nowIso()
      const run: RunRecord = existing
        ? { ...existing, status: 'queued', user_message_id: data.user_message_id }
        : {
            id: data.run_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            agent_id: state.thread?.agent_id ?? '',
            user_message_id: data.user_message_id,
            status: 'queued',
            created_at: ts,
          }
      return { ...nextBase, runs: upsertRun(state.runs, run) }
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
      return { ...nextBase, runs: upsertRun(state.runs, run) }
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
      return { ...nextBase, runs: upsertRun(state.runs, run) }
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
      return { ...nextBase, tools: upsertTool(state.tools, tool) }
    }
    case 'tool.finished': {
      const data = event.data as ToolFinishedData
      const existing = state.tools.find((t) => t.tool_call_id === data.tool_call_id)
      const tool: ToolRecord = existing
        ? { ...existing, status: 'finished', is_error: data.is_error, summary: data.summary }
        : {
            tool_call_id: data.tool_call_id,
            run_id: event.run_id ?? '',
            name: 'tool',
            status: 'finished',
            is_error: data.is_error,
            summary: data.summary,
          }
      return { ...nextBase, tools: upsertTool(state.tools, tool) }
    }
    case 'agent_files.synced': {
      const data = event.data as AgentFilesSyncedData
      const sync = { run_id: event.run_id ?? '', agent_id: data.agent_id, items: data.items }
      return { ...nextBase, fileSyncs: [...nextBase.fileSyncs, sync] }
    }
    default:
      return nextBase
  }
}

const nowIso = () => new Date().toISOString()

function upsert<T>(list: T[], next: T, isSame: (item: T) => boolean): T[] {
  return list.some(isSame) ? list.map((item) => (isSame(item) ? next : item)) : [...list, next]
}

const upsertMessage = (messages: MessageRecord[], next: MessageRecord) =>
  upsert(messages, next, (m) => m.id === next.id)
const upsertRun = (runs: RunRecord[], next: RunRecord) => upsert(runs, next, (r) => r.id === next.id)
const upsertTool = (tools: ToolRecord[], next: ToolRecord) =>
  upsert(tools, next, (t) => t.tool_call_id === next.tool_call_id)
