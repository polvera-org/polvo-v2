import { expect, test } from 'vitest'
import type { MessageRecord, MessageRole, QueuedMessage, RunOutcome, RunRecord } from '../../api/types'
import { isQueueHeld } from './isQueueHeld'

const at = (minute: number) => `2026-01-01T00:0${minute}:00.000Z`

/** Turns that start at minute 1, 2, …, and a message that waits since half a minute after the start of turn `during`. */
const chat = (during: number, ...turns: [MessageRole, RunOutcome | undefined][]) => ({
  messages: turns.map(([role], n) => ({ id: `m${n}`, role }) as MessageRecord),
  runs: turns.map(
    ([, outcome], n) => ({ id: `r${n}`, user_message_id: `m${n}`, outcome, created_at: at(n + 1) }) as RunRecord,
  ),
  queued: [{ id: 'q', text: 'Later', created_at: at(during).replace(':00.', ':30.') } as QueuedMessage],
})

test('a stop or a failure holds the queue', () => {
  expect(isQueueHeld(chat(1))).toBe(false)
  expect(isQueueHeld(chat(1, ['user', undefined]))).toBe(false)
  expect(isQueueHeld(chat(1, ['user', 'succeeded']))).toBe(false)
  expect(isQueueHeld(chat(1, ['user', 'cancelled']))).toBe(true)
  expect(isQueueHeld(chat(1, ['teammate', 'failed']))).toBe(true)
  expect(isQueueHeld(chat(1, ['outside', 'cancelled']))).toBe(true)
  expect(isQueueHeld(chat(1, ['outside', 'failed']))).toBe(false)
})

test('only the user lets it go', () => {
  for (const other of ['teammate', 'outside'] as const) {
    expect(isQueueHeld(chat(1, ['user', 'cancelled'], [other, 'succeeded']))).toBe(true)
    expect(isQueueHeld(chat(1, ['user', 'cancelled'], [other, 'failed']))).toBe(true)
    // Also while that turn runs.
    expect(isQueueHeld(chat(1, ['user', 'cancelled'], [other, undefined]))).toBe(true)
    // The user wrote again during that turn.
    expect(isQueueHeld(chat(2, ['user', 'cancelled'], [other, undefined]))).toBe(false)
    expect(isQueueHeld(chat(2, ['user', 'cancelled'], [other, 'succeeded']))).toBe(false)
  }
  expect(isQueueHeld(chat(1, ['user', 'cancelled'], ['user', undefined]))).toBe(false)
  expect(isQueueHeld(chat(1, ['user', 'cancelled'], ['user', 'succeeded']))).toBe(false)
  expect(isQueueHeld(chat(1, ['user', 'cancelled'], ['user', 'failed']))).toBe(true)
})

test('it is still held when the page has not loaded the turn that failed', () => {
  const { messages, runs, queued } = chat(1, ['user', 'cancelled'], ['teammate', 'succeeded'])
  expect(isQueueHeld({ messages: messages.slice(1), runs: runs.slice(1), queued })).toBe(true)
})
