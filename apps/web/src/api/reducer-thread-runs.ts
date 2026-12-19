import type { EventEnvelope } from './types'
import type { RunFinishedData, RunQueuedData, RunRecord, RunStartedData, RunUsageData } from './types'
import type { LiveThreadState } from './reducer'
import { nowIso, upsertRun } from './reducer-thread-upsert'

export function applyRunThreadEvent(
  state: LiveThreadState,
  nextBase: LiveThreadState,
  event: EventEnvelope,
): LiveThreadState | null {
  switch (event.kind) {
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
    default:
      return null
  }
}