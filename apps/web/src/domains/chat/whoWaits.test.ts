import { expect, it } from 'vitest'
import type { RunRecord, WorkflowRun } from '../../api/types'
import { whoWaits } from './whoWaits'

const run = (more: Partial<RunRecord> = {}): RunRecord => ({
  id: 'r1',
  space_id: 's',
  thread_id: 't',
  agent_id: 'ada',
  user_message_id: 'm1',
  status: 'running',
  created_at: '',
  ...more,
})

const workflow = (step: Partial<WorkflowRun['steps'][number]>): WorkflowRun => ({
  id: 'w',
  name: 'answer',
  state: 'running',
  stopping: false,
  created_at: '',
  steps: [{ id: 'reply', type: 'agent_turn', depends_on: [], state: 'running', thread_id: 't', ...step }],
})

const task = { from_thread_id: 'main', workflow_step: false }

it('is the chat that gave the running turn its task', () => {
  expect(whoWaits(run({ task }), [], 't')).toEqual(task)
  expect(whoWaits(run({ task, status: 'queued' }), [], 't')).toEqual(task)
})

it('is a workflow whose step runs in the chat that started it', () => {
  expect(whoWaits(run(), [workflow({})], 't')).toEqual({ workflow_step: true })
})

it('is nobody for a turn of the owner, one that already stops, or no turn', () => {
  expect(whoWaits(run(), [], 't')).toBeUndefined()
  expect(whoWaits(run({ task, status: 'cancelling' }), [], 't')).toBeUndefined()
  expect(whoWaits(undefined, [workflow({})], 't')).toBeUndefined()
  // A teammate's step runs in a chat of its own, and a step that ended waits for nothing.
  expect(whoWaits(run(), [workflow({ agent_id: 'ada', thread_id: 'other' })], 't')).toBeUndefined()
  expect(whoWaits(run(), [workflow({ state: 'done' })], 't')).toBeUndefined()
})
