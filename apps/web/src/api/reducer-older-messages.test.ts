import { expect, it } from 'vitest'
import { createInitialThreadState, threadReducer, type ThreadState } from './reducer'
import type { EventEnvelope, MessageRecord, RunRecord, ThreadSnapshot, ToolRecord } from './types'

const at = (n: number) => `2026-12-19T12:00:${String(n).padStart(2, '0')}.000Z`

function message(n: number, run: string): MessageRecord {
  return {
    id: `m${n}`,
    space_id: 's',
    thread_id: 't',
    run_id: run,
    role: 'assistant',
    text: `m${n}`,
    status: 'completed',
    created_at: at(n),
    updated_at: at(n),
  }
}

const run = (id: string, status: RunRecord['status']): RunRecord => ({
  id,
  space_id: 's',
  thread_id: 't',
  agent_id: 'polvo',
  user_message_id: '',
  status,
  created_at: at(0),
})

const tool = (id: string, run_id: string): ToolRecord => ({ tool_call_id: id, run_id, name: 'bash', input: {}, started_at: at(0) })

function snapshot(part: Partial<ThreadSnapshot>): ThreadSnapshot {
  return {
    v: 1,
    space_id: 's',
    cursor: 10,
    thread: { id: 't', space_id: 's', agent_id: 'polvo', title: 'Chat', created_at: at(0), updated_at: at(0) },
    messages: [],
    runs: [],
    tools: [],
    ...part,
  }
}

/** A chat that shows m3 and m4 of a run that still works, and has older messages. */
function loaded(): ThreadState {
  return threadReducer(createInitialThreadState('s', 't'), {
    type: 'snapshot.loaded',
    snapshot: snapshot({
      messages: [message(3, 'r2'), message(4, 'r2')],
      has_older: true,
      runs: [run('r2', 'running')],
      tools: [tool('c3', 'r2')],
    }),
  })
}

const older = snapshot({
  messages: [message(1, 'r1'), message(2, 'r2')],
  has_older: false,
  // The server saw r2 before the page did.
  runs: [run('r1', 'succeeded'), run('r2', 'queued')],
  tools: [tool('c1', 'r1'), tool('c2', 'r2')],
  file_syncs: [{ run_id: 'r1', agent_id: 'polvo', items: [] }],
})

const ids = (state: ThreadState) => state.messages.map((m) => m.id)

it('puts older messages before the loaded ones, with their runs and tool calls', () => {
  let state = loaded()
  expect(state.older).toBe('more')
  state = threadReducer(state, { type: 'older.loading' })
  state = threadReducer(state, { type: 'older.loaded', before: 'm3', page: older })

  expect(ids(state)).toEqual(['m1', 'm2', 'm3', 'm4'])
  expect(state.runs.map((r) => `${r.id} ${r.status}`)).toEqual(['r1 succeeded', 'r2 running'])
  expect(state.tools.map((t) => t.tool_call_id)).toEqual(['c1', 'c2', 'c3'])
  expect(state.fileSyncs).toHaveLength(1)
  expect(state.older).toBe('none')
})

it('keeps a message that arrived while older ones loaded', () => {
  let state = threadReducer(loaded(), { type: 'older.loading' })
  const event: EventEnvelope = {
    v: 1,
    space_id: 's',
    cursor: 11,
    thread_id: 't',
    run_id: 'r2',
    kind: 'message.created',
    created_at: at(5),
    data: { message_id: 'm5', role: 'assistant', text: 'm5', status: 'streaming' },
  }
  state = threadReducer(state, { type: 'event.received', event })
  state = threadReducer(state, { type: 'older.loaded', before: 'm3', page: older })
  expect(ids(state)).toEqual(['m1', 'm2', 'm3', 'm4', 'm5'])
})

it('leaves out older messages that no longer fit the start of the chat', () => {
  let state = threadReducer(loaded(), { type: 'older.loading' })
  state = threadReducer(state, { type: 'older.loaded', before: 'm9', page: older })
  expect(ids(state)).toEqual(['m3', 'm4'])
  expect(state.older).toBe('more')
})

it('keeps the older messages on the page when the stream opens again', () => {
  let state = threadReducer(loaded(), { type: 'older.loaded', before: 'm3', page: { ...older, has_older: true } })
  // The page asked for all from m1, its oldest.
  state = threadReducer(state, { type: 'loading' })
  const again = snapshot({ messages: [1, 2, 3, 4, 5].map((n) => message(n, 'r2')), has_older: true, cursor: 20 })
  state = threadReducer(state, { type: 'snapshot.loaded', snapshot: again })
  expect(ids(state)).toEqual(['m1', 'm2', 'm3', 'm4', 'm5'])
  expect(state.older).toBe('more')
})

it('says that a load failed, and loads again', () => {
  let state = threadReducer(loaded(), { type: 'older.loading' })
  state = threadReducer(state, { type: 'older.failed' })
  expect(state.older).toBe('failed')
  state = threadReducer(state, { type: 'older.loading' })
  state = threadReducer(state, { type: 'older.loaded', before: 'm3', page: older })
  expect(ids(state)).toEqual(['m1', 'm2', 'm3', 'm4'])
})

it('remembers that the chat holds text from outside, also in a message that is not loaded', () => {
  const load = (outside?: boolean) =>
    threadReducer(createInitialThreadState('s', 't'), { type: 'snapshot.loaded', snapshot: snapshot({ outside }) })
  expect(load(true).outside).toBe(true)
  expect(load().outside).toBe(false)
})
