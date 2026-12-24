import type { RunRecord, RunTrace, TraceMessage, TraceTeammateTurn, TraceToolCall, TraceUsage } from '../../api'

/** One thing that happened in a turn, and when. */
export type Entry = { key: string; at: number } & (
  | { kind: 'message'; message: TraceMessage }
  | { kind: 'tool'; tool: TraceToolCall }
  | { kind: 'teammate'; turn: TraceTeammateTurn }
  | { kind: 'usage'; usage: TraceUsage }
)

/** All that a trace holds, in the order it happened. */
export function entriesOf({ messages, tools, teammate_turns, usage }: RunTrace): Entry[] {
  const entries: Entry[] = [
    // A reply that has only begun has no text yet.
    ...messages
      .filter(({ text }) => text)
      .map((message) => ({ kind: 'message' as const, key: message.id, at: Date.parse(message.created_at), message })),
    ...tools.map((tool) => ({ kind: 'tool' as const, key: tool.tool_call_id, at: Date.parse(tool.started_at), tool })),
    ...teammate_turns.map((turn) => ({ kind: 'teammate' as const, key: turn.id, at: Date.parse(turn.created_at), turn })),
    ...usage.map((usage, n) => ({ kind: 'usage' as const, key: `usage-${n}`, at: Date.parse(usage.at), usage })),
  ]
  // What has the same time stays in the order above.
  return entries.sort((a, b) => a.at - b.at)
}

/** Whether nothing of a trace can change any more: the turn has ended, and so have the ones it gave away. */
export const isOver = ({ turn, teammate_turns }: RunTrace) => [turn, ...teammate_turns].every(({ outcome }) => outcome)

/** How long a turn worked. A restart cuts a turn off long before it is written down as ended, so that one is not known. */
export function workedFor({ outcome, started_at, finished_at }: RunRecord): number | undefined {
  if (outcome === 'interrupted' || !started_at || !finished_at) return undefined
  return Date.parse(finished_at) - Date.parse(started_at)
}

/** The same for the turn of a trace, which also has the last sign of one that a restart cut off. */
export function traceTime({ turn, messages, tools }: RunTrace): number | undefined {
  if (turn.outcome !== 'interrupted') return workedFor(turn)
  if (!turn.started_at) return undefined
  const start = Date.parse(turn.started_at)
  const signs = [...messages.map(({ updated_at }) => updated_at), ...tools.map(({ started_at }) => started_at)]
  return Math.max(start, ...signs.map((at) => Date.parse(at))) - start
}
