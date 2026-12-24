import { expect, it } from 'vitest'
import { createInitialThreadState, threadReducer, type ThreadState } from './reducer'
import type { EventEnvelope, QueuedMessage, ThreadSnapshot } from './types'

const waiting = (id: string): QueuedMessage => ({ id, text: id, created_at: '2026-12-19T12:00:03.000Z' })

const snapshot = (cursor: number, queued?: QueuedMessage[]): ThreadSnapshot => ({
  v: 1,
  space_id: 's',
  cursor,
  thread: { id: 't', space_id: 's', agent_id: 'a', title: 'Main', created_at: '', updated_at: '' },
  messages: [],
  runs: [],
  tools: [],
  queued,
})

const changed = (cursor: number, queued: QueuedMessage[], thread = 't'): EventEnvelope => ({
  v: 1,
  space_id: 's',
  cursor,
  thread_id: thread,
  kind: 'queue.changed',
  created_at: '2026-12-19T12:00:04.000Z',
  data: { queued },
})

const loaded = (queued?: QueuedMessage[]): ThreadState =>
  threadReducer(createInitialThreadState('s', 't'), { type: 'snapshot.loaded', snapshot: snapshot(10, queued) })

it('a chat shows what waits on the server, also after the page is loaded again', () => {
  expect(loaded([waiting('q1'), waiting('q2')]).queued.map((item) => item.id)).toEqual(['q1', 'q2'])
  // A server from before the queue has none.
  expect(loaded().queued).toEqual([])
})

it('each change brings all that waits now, and the last one is empty', () => {
  let state = loaded([waiting('q1')])
  state = threadReducer(state, { type: 'event.received', event: changed(11, [waiting('q1'), waiting('q2')]) })
  expect(state.queued).toHaveLength(2)
  state = threadReducer(state, { type: 'event.received', event: changed(12, []) })
  expect(state.queued).toEqual([])
})

it('a change that arrives after a newer one changes nothing', () => {
  // The server told of a new message (13) before it told that the queue before it was sent (12).
  let state = loaded([waiting('q1')])
  state = threadReducer(state, { type: 'event.received', event: changed(13, [waiting('q2')]) })
  state = threadReducer(state, { type: 'event.received', event: changed(12, []) })
  expect(state.queued.map((item) => item.id)).toEqual(['q2'])
  // The cursor of the snapshot stays: other events of before 13 still count.
  expect(state.cursor).toBe(10)
  // A page that loads the chat again starts from its snapshot.
  state = threadReducer(state, { type: 'snapshot.loaded', snapshot: snapshot(11, [waiting('q1')]) })
  state = threadReducer(state, { type: 'event.received', event: changed(12, []) })
  expect(state.queued).toEqual([])
})

it('a change from before the snapshot, or of another chat, changes nothing', () => {
  let state = loaded([waiting('q1')])
  state = threadReducer(state, { type: 'event.received', event: changed(9, []) })
  state = threadReducer(state, { type: 'event.received', event: changed(11, [], 'other') })
  expect(state.queued).toHaveLength(1)
})
