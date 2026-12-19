import { describe, expect, it } from 'vitest'
import { buildEventsUrl } from './client'
import {
  applyThreadEvent,
  createInitialLiveThreadState,
  getActiveRun,
  liveThreadReducer,
  type LiveThreadState,
} from './reducer'
import type { EventEnvelope, ThreadSnapshot } from './types'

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

function loadedState(cursor = 42): LiveThreadState {
  const initial = createInitialLiveThreadState('space_demo', 'thread_demo_main')
  return liveThreadReducer(initial, {
    type: 'snapshot.loaded',
    snapshot: makeSnapshot(cursor),
  })
}

describe('liveThreadReducer', () => {
  it('deduplicates replayed and out-of-order cursor 42 without appending anything', () => {
    const state = loadedState(42)

    const replay42: EventEnvelope = {
      v: 1,
      space_id: 'space_demo',
      cursor: 42,
      thread_id: 'thread_demo_main',
      run_id: 'run_01',
      kind: 'message.delta',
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
      data: { message_id: 'msg_x', role: 'user', text: 'Wrong space', status: 'completed' },
    }
    expect(applyThreadEvent(state, otherSpaceEvent)).toBe(state)
  })

  it('preserves the unsent draft on stream.reset and subsequent snapshot refetch', () => {
    let state = loadedState(42)
    state = liveThreadReducer(state, {
      type: 'draft.changed',
      draft: 'My unsent important message',
    })

    const resetEvent: EventEnvelope = {
      v: 1,
      space_id: 'space_demo',
      cursor: 50,
      thread_id: '',
      kind: 'stream.reset',
      data: { reason: 'cursor_expired', current_cursor: 50 },
    }
    state = liveThreadReducer(state, { type: 'event.received', event: resetEvent })
    expect(state.needsResync).toBe(true)
    expect(state.resyncReason).toBe('cursor_expired')
    expect(state.status).toBe('reconnecting')
    expect(state.draft).toBe('My unsent important message')

    // Refetched snapshot arrives with a newer cursor and still preserves the draft.
    state = liveThreadReducer(state, {
      type: 'snapshot.loaded',
      snapshot: makeSnapshot(50),
    })
    expect(state.needsResync).toBe(false)
    expect(state.resyncReason).toBeNull()
    expect(state.cursor).toBe(50)
    expect(state.status).toBe('connected')
    expect(state.draft).toBe('My unsent important message')
  })

  it('requests resync on cursor gap while preserving the unsent draft', () => {
    let state = loadedState(10)
    state = liveThreadReducer(state, { type: 'draft.changed', draft: 'keep me' })

    const gapEvent: EventEnvelope = {
      v: 1,
      space_id: 'space_demo',
      cursor: 13,
      thread_id: 'thread_demo_main',
      kind: 'message.delta',
      data: { message_id: 'msg_02', text: 'skipped' },
    }
    const next = applyThreadEvent(state, gapEvent)
    expect(next.needsResync).toBe(true)
    expect(next.resyncReason).toBe('cursor_gap')
    expect(next.cursor).toBe(10)
    expect(next.draft).toBe('keep me')
    expect(next.messages[1].text).toBe('World')
  })

  it('applies a full streaming turn lifecycle sequentially without duplicating messages', () => {
    let state = loadedState(10)

    const events: EventEnvelope[] = [
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 11,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.created',
        data: { message_id: 'msg_03', role: 'user', text: 'Hi', status: 'completed' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 12,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'run.queued',
        data: { run_id: 'run_02', user_message_id: 'msg_03' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 13,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'run.started',
        data: { run_id: 'run_02' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 14,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'tool.started',
        data: { tool_call_id: 'tool_02', name: 'inspect_workspace', summary: 'Scanning' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 15,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'tool.finished',
        data: { tool_call_id: 'tool_02', is_error: false, summary: 'Ready' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 16,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.created',
        data: { message_id: 'msg_04', role: 'assistant', text: '', status: 'streaming' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 17,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.delta',
        data: { message_id: 'msg_04', text: 'Ack: ' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 18,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.delta',
        data: { message_id: 'msg_04', text: 'Hi' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 19,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'message.completed',
        data: { message_id: 'msg_04', text: 'Ack: Hi' },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 20,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'run.usage',
        data: { input_tokens: 10, output_tokens: 5 },
      },
      {
        v: 1,
        space_id: 'space_demo',
        cursor: 21,
        thread_id: 'thread_demo_main',
        run_id: 'run_02',
        kind: 'run.finished',
        data: { outcome: 'cancelled' },
      },
    ]

    for (const ev of events) {
      state = applyThreadEvent(state, ev)
      // Replaying the same event immediately must be a no-op.
      expect(applyThreadEvent(state, ev)).toBe(state)
    }

    expect(state.cursor).toBe(21)
    expect(state.messages).toHaveLength(4)
    expect(state.messages[3].text).toBe('Ack: Hi')
    expect(state.messages[3].status).toBe('completed')
    expect(state.tools).toHaveLength(1)
    expect(state.tools[0].status).toBe('finished')
    expect(state.tools[0].summary).toBe('Ready')
    expect(getActiveRun(state)).toBeUndefined()
    expect(state.runs.at(-1)?.outcome).toBe('cancelled')
    expect(state.runs.at(-1)?.input_tokens).toBe(10)
    expect(state.runs.at(-1)?.output_tokens).toBe(5)
  })

  it('advances space cursor for events belonging to another thread', () => {
    const state = loadedState(10)
    const otherThreadEvent: EventEnvelope = {
      v: 1,
      space_id: 'space_demo',
      cursor: 11,
      thread_id: 'thread_other',
      kind: 'message.created',
      data: { message_id: 'msg_other', role: 'user', text: 'Elsewhere', status: 'completed' },
    }
    const next = applyThreadEvent(state, otherThreadEvent)
    expect(next.cursor).toBe(11)
    expect(next.messages).toHaveLength(2)
  })

  it('builds SSE URLs without credentials in query params', () => {
    const url = buildEventsUrl('space_demo', 42)
    expect(url).toBe('/api/v1/spaces/space_demo/events?after=42')
    expect(url).not.toMatch(/token|key|secret|bearer|auth/i)
  })
})
