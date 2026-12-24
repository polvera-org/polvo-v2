import { expect, test } from 'vitest'
import type { MessageRecord, MessageRole, RunOutcome, RunRecord } from '../../api/types'
import { isQueueHeld } from './isQueueHeld'

const chat = (...turns: [MessageRole, RunOutcome | undefined][]) => ({
  messages: turns.map(([role], n) => ({ id: `m${n}`, role }) as MessageRecord),
  runs: turns.map(([, outcome], n) => ({ id: `r${n}`, user_message_id: `m${n}`, outcome }) as RunRecord),
})

test('a stop holds the queue until a turn of the user succeeds', () => {
  expect(isQueueHeld(chat())).toBe(false)
  expect(isQueueHeld(chat(['user', 'cancelled']))).toBe(true)
  expect(isQueueHeld(chat(['user', 'cancelled'], ['outside', 'succeeded']))).toBe(true)
  expect(isQueueHeld(chat(['user', 'cancelled'], ['user', 'succeeded'], ['outside', 'succeeded']))).toBe(false)
  expect(isQueueHeld(chat(['user', 'succeeded'], ['outside', 'cancelled']))).toBe(true)
  expect(isQueueHeld(chat(['user', 'succeeded'], ['outside', 'failed']))).toBe(false)
  expect(isQueueHeld(chat(['user', 'cancelled'], ['outside', 'failed']))).toBe(true)
})
