import { expect, it } from 'vitest'
import type { RunTrace, TraceMessage, TraceTeammateTurn, TraceToolCall, TraceUsage } from '../../api'
import example from '../../../../../contracts/v1/examples/trace.json'
import { entriesOf, isOver, traceTime, workedFor } from './timeline'

const trace = (more: Partial<RunTrace> = {}) => ({ ...(example as RunTrace), ...more })
const at = (second: number) => new Date(Date.UTC(2026, 11, 24, 10, 0, second)).toISOString()
const message = (id: string, second: number, more: Partial<TraceMessage> = {}) =>
  ({ id, role: 'assistant', text: id, created_at: at(second), updated_at: at(second), ...more }) as TraceMessage
const tool = (tool_call_id: string, second: number) => ({ tool_call_id, name: 'bash', started_at: at(second) }) as TraceToolCall
const usage = (more: Partial<TraceUsage> = {}) => ({ ...(example as RunTrace).usage[0], ...more })

it('puts all that happened in the order of time', () => {
  expect(entriesOf(trace()).map(({ key }) => key)).toEqual(['msg_01', 'tool_01', 'run_02', 'tool_02', 'msg_02', 'usage-0'])
})

it('keeps what was asked before what happened at the same moment, and shows no empty reply', () => {
  const entries = entriesOf(
    trace({
      messages: [message('asked', 1), message('begun', 2, { text: '' })],
      tools: [tool('call', 1)],
      teammate_turns: [],
      usage: [usage({ at: at(1) })],
    }),
  )
  expect(entries.map(({ key }) => key)).toEqual(['asked', 'call', 'usage-0'])
})

it('is over when the turn and the ones it gave away have ended', () => {
  expect(isOver(trace())).toBe(false)
  const ended = { ...trace().teammate_turns[0], outcome: 'succeeded' } as TraceTeammateTurn
  expect(isOver(trace({ teammate_turns: [ended] }))).toBe(true)
  expect(isOver(trace({ teammate_turns: [], turn: { ...trace().turn, outcome: undefined } }))).toBe(false)
})

it('counts the time of a turn that a restart cut off until its last sign', () => {
  const turn = { ...trace().turn, outcome: 'interrupted' as const, started_at: at(0), finished_at: at(50) }
  const cutOff = trace({ turn, messages: [message('a', 1, { updated_at: at(4) })], tools: [tool('b', 9)] })
  expect(traceTime(cutOff)).toBe(9_000)
  expect(workedFor(turn)).toBeUndefined()
  expect(traceTime({ ...cutOff, turn: { ...turn, outcome: 'failed' } })).toBe(50_000)
  expect(traceTime({ ...cutOff, turn: { ...turn, outcome: undefined, finished_at: undefined } })).toBeUndefined()
})
