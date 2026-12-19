import type { MessageRecord, RunRecord, ToolRecord } from './types'

export function nowIso(): string {
  return new Date().toISOString()
}

export function upsertMessage(messages: MessageRecord[], next: MessageRecord): MessageRecord[] {
  const index = messages.findIndex((m) => m.id === next.id)
  if (index === -1) return [...messages, next]
  const updated = messages.slice()
  updated[index] = next
  return updated
}

export function upsertRun(runs: RunRecord[], next: RunRecord): RunRecord[] {
  const index = runs.findIndex((r) => r.id === next.id)
  if (index === -1) return [...runs, next]
  const updated = runs.slice()
  updated[index] = next
  return updated
}

export function upsertTool(tools: ToolRecord[], next: ToolRecord): ToolRecord[] {
  const index = tools.findIndex((t) => t.tool_call_id === next.tool_call_id)
  if (index === -1) return [...tools, next]
  const updated = tools.slice()
  updated[index] = next
  return updated
}