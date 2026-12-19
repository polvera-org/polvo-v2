import type { EventEnvelope } from './types'
import type { ToolFinishedData, ToolRecord, ToolStartedData } from './types'
import type { LiveThreadState } from './reducer'
import { upsertTool } from './reducer-thread-upsert'

export function applyToolThreadEvent(
  state: LiveThreadState,
  nextBase: LiveThreadState,
  event: EventEnvelope,
): LiveThreadState | null {
  switch (event.kind) {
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
    default:
      return null
  }
}