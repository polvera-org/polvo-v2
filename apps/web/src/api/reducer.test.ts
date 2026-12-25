import { describe, expect, it } from 'vitest'
import {
  applyThreadEvent,
  createInitialThreadState,
  getActiveRun,
  threadReducer,
  type ThreadState,
} from './reducer'
import type { EventEnvelope, ThreadSnapshot } from './types'
import { mapUnknownError } from './errors'

function makeSnapshot(cursor = 42): ThreadSnapshot {
  return {
    v: 1,
    space_id: 'space_demo',
    cursor,
    thread: {
      id: 'thread_demo_main',
      space_id: 'space_demo',
      agent_id: 'agent_demo_polvo',
      title: 'Main',
      created_at: '2026-12-19T12:00:00.000Z',
      updated_at: '2026-12-19T12:00:05.000Z',
    },
    messages: [
      {
        id: 'msg_01',
        space_id: 'space_demo',
        thread_id: 'thread_demo_main',
        run_id: 'run_01',
        role: 'user',
        text: 'Hello',
        status: 'completed',
        created_at: '2026-12-19T12:00:01.000Z',
        updated_at: '2026-12-19T12:00:01.000Z',
      },
      {
        id: 'msg_02',
        space_id: 'space_demo',
        thread_id: 'thread_demo_main',
        run_id: 'run_01',
        role: 'assistant',
        text: 'World',
        status: 'completed',
        created_at: '2026-12-19T12:00:02.000Z',
        updated_at: '2026-12-19T12:00:05.000Z',
      },
    ],
    runs: [
      {
        id: 'run_01',
        space_id: 'space_demo',
        thread_id: 'thread_demo_main',
        agent_id: 'agent_demo_polvo',
        user_message_id: 'msg_01',
        status: 'succeeded',
        outcome: 'succeeded',
        created_at: '2026-12-19T12:00:01.000Z',
      },
    ],
    tools: [],
  }
}

function loadedState(cursor = 42): ThreadState {
  const initial = createInitialThreadState('space_demo', 'thread_demo_main')
  return threadReducer(initial, {
    type: 'snapshot.loaded',
    snapshot: makeSnapshot(cursor),
  })
}

describe('threadReducer', () => {
  it('skips events that the snapshot already includes', () => {
    const state = loadedState(42)

    const replay42: EventEnvelope = {
      v: 1,
      space_id: 'space_demo',
      cursor: 42,
      thread_id: 'thread_demo_main',
      run_id: 'run_01',
      kind: 'message.delta',
      created_at: '2026-12-19T12:00:09.000Z',
      data: { message_id: 'msg_02', text: ' DUPLICATE' },
    }
    const after42 = applyThreadEvent(state, replay42)
    expect(after42).toBe(state)
    expect(after42.messages).toHaveLength(2)
    expect(after42.messages[1].text).toBe('World')

    const replay41: EventEnvelope = {
      v: 1,
      space_id: 'space_demo',
      cursor: 41,
      thread_id: 'thread_demo_main',
      run_id: 'run_01',
      kind: 'message.created',
      created_at: '2026-12-19T12:00:09.000Z',
      data: { message_id: 'msg_old', role: 'assistant', text: 'Stale', status: 'completed' },
    }
    const after41 = applyThreadEvent(after42, replay41)
    expect(after41).toBe(state)
    expect(after41.messages).toHaveLength(2)
  })

  it('ignores events belonging to a different space_id', () => {
    const state = loadedState(42)
    const otherSpaceEvent: EventEnvelope = {
      v: 1,
      space_id: 'space_other',
      cursor: 43,
      thread_id: 'thread_demo_main',
      kind: 'message.created',
      created_at: '2026-12-19T12:00:09.000Z',
      data: { message_id: 'msg_x', role: 'user', text: 'Wrong space', status: 'completed' },
    }
    expect(applyThreadEvent(state, otherSpaceEvent)).toBe(state)
  })

  it('holds events while a snapshot loads and applies only the newer ones after it', () => {
    const delta = (cursor: number, text: string): EventEnvelope => ({
      v: 1,
      space_id: 'space_demo',
      cursor,
      thread_id: 'thread_demo_main',
      run_id: 'run_01',
      kind: 'message.delta',
      created_at: '2026-12-19T12:00:09.000Z',
      data: { message_id: 'msg_02', text },
    })
    let state = loadedState(42)
    state = threadReducer(state, { type: 'draft.changed', draft: 'My unsent message' })
    state = threadReducer(state, { type: 'loading' })
    expect(state.status).toBe('reconnecting')

    state = applyThreadEvent(state, delta(50, ' in the snapshot'))
    state = applyThreadEvent(state, delta(51, ' and'))
    state = applyThreadEvent(state, delta(52, ' more'))
    expect(state.messages[1].text).toBe('World')

    state = threadReducer(state, { type: 'snapshot.loaded', snapshot: makeSnapshot(50) })
    expect(state.messages[1].text).toBe('World and more')
    expect(state.status).toBe('connected')
    expect(state.draft).toBe('My unsent message')

    state = applyThreadEvent(state, delta(53, '!'))
    expect(state.messages[1].text).toBe('World and more!')
  })

  it('applies events as they arrive when a snapshot fails to load', () => {
    const delta = (cursor: number, text: string): EventEnvelope => ({
      v: 1,
      space_id: 'space_demo',
      cursor,
      thread_id: 'thread_demo_main',
      run_id: 'run_01',
      kind: 'message.delta',
      created_at: '2026-12-19T12:00:09.000Z',
      data: { message_id: 'msg_02', text },
    })
    let state = threadReducer(loadedState(42), { type: 'loading' })
    state = applyThreadEvent(state, delta(43, ' and'))
    state = threadReducer(state, { type: 'snapshot.failed' })
    expect(state.status).toBe('error')
    expect(state.messages[1].text).toBe('World and')

    state = applyThreadEvent(state, delta(44, ' more'))
    expect(state.held).toBeNull()
    expect(state.messages[1].text).toBe('World and more')
  })

  it('loads again after a failed load, and keeps why a message was not sent', () => {
    const error = mapUnknownError(new Error('Not sent'))
    let state = threadReducer(loadedState(42), { type: 'loading' })
    state = threadReducer(state, { type: 'snapshot.failed' })
    // The status says it: there is no second message.
    expect(state.error).toBeNull()

    state = threadReducer(state, { type: 'error.set', error })
    state = threadReducer(state, { type: 'loading' })
    expect(state.status).toBe('loading')
    state = threadReducer(state, { type: 'snapshot.failed' })
    expect(state.error).toEqual(error)

    state = threadReducer(state, { type: 'connection.status', status: 'reconnecting' })
    state = threadReducer(state, { type: 'loading' })
    expect(state.status).toBe('reconnecting')
  })

  it('applies a full streaming turn lifecycle sequentially without duplicating messages', () => {
    let state = loadedState(10)
    const picture = { name: 'a.png', width: 1440, height: 900 }

    const events: EventEnvelope[] = [
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 11,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.created',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { message_id: 'msg_03', role: 'user', text: 'Hi', status: 'completed' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 12,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'run.queued',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { run_id: 'run_02', user_message_id: 'msg_03' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 13,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'run.started',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { run_id: 'run_02' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 14,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'tool.started',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { tool_call_id: 'tool_02', name: 'inspect_workspace', input: { path: 'a.md' } },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 15,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'tool.finished',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { tool_call_id: 'tool_02', is_error: false, output: 'Ready', images: [picture] },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 16,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.created',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { message_id: 'msg_04', role: 'assistant', text: '', status: 'streaming' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 17,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.delta',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { message_id: 'msg_04', text: 'Ack: ' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 18,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.delta',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { message_id: 'msg_04', text: 'Hi' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 19,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.completed',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { message_id: 'msg_04', text: 'Ack: Hi' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 20,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'run.usage',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { input_tokens: 10, output_tokens: 5 },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 21,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'run.finished',
        created_at: '2026-12-19T12:00:09.000Z',
        data: { outcome: 'cancelled' },
      },
    ]

    for (const ev of events) {
      state = applyThreadEvent(state, ev)
    }

    expect(state.messages).toHaveLength(4)
    expect(state.messages[3].text).toBe('Ack: Hi')
    expect(state.messages[3].status).toBe('completed')
    expect(state.tools).toHaveLength(1)
    expect(state.tools[0].finished_at).toBe('2026-12-19T12:00:09.000Z')
    expect(state.tools[0].output).toBe('Ready')
    expect(state.tools[0].images).toEqual([picture])
    expect(getActiveRun(state)).toBeUndefined()
    expect(state.runs.at(-1)?.outcome).toBe('cancelled')
    expect(state.runs.at(-1)?.input_tokens).toBe(10)
    expect(state.runs.at(-1)?.output_tokens).toBe(5)
  })

  it('ignores events of another thread', () => {
    const state = loadedState(10)
    const otherThreadEvent: EventEnvelope = {
      v: 1,
      space_id: 'space_demo',
      cursor: 11,
      thread_id: 'thread_other',
      kind: 'message.created',
      created_at: '2026-12-19T12:00:09.000Z',
      data: { message_id: 'msg_other', role: 'user', text: 'Elsewhere', status: 'completed' },
    }
    expect(applyThreadEvent(state, otherThreadEvent)).toBe(state)
  })
})
