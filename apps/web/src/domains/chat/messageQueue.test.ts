import { describe, expect, it } from 'vitest'
import type { RunRecord } from '../../api'
import {
  dequeue,
  enqueue,
  isQueuePaused,
  mergeQueued,
  queuedIn,
  releasingRun,
  sentAfterRun,
  takeNext,
} from './messageQueue'

function run(id: string, outcome?: RunRecord['outcome']): RunRecord {
  return {
    id,
    space_id: 's',
    thread_id: 't',
    agent_id: 'a',
    user_message_id: 'm',
    status: outcome ?? 'running',
    outcome,
  } as RunRecord
}

function queueIn(thread: string, ...texts: string[]) {
  for (const text of texts) enqueue(thread, text, [])
}

describe('message queue', () => {
  it('waits while the agent is busy', () => {
    queueIn('busy', 'next')
    expect(releasingRun('busy', [run('r1')], true)).toBeNull()
    expect(isQueuePaused('busy', [run('r1')], true)).toBe(false)
  })

  it('lets one message go after each reply that succeeded', () => {
    queueIn('done', 'first', 'second')
    const runs = [run('r1', 'succeeded')]
    expect(releasingRun('done', runs, false)).toBe('r1')
    expect(takeNext('done', 'r1')?.text).toBe('first')
    // The same finished run never lets a second message go.
    expect(takeNext('done', 'r1')).toBeUndefined()
    dequeue('done', queuedIn('done')[0].id)
    expect(releasingRun('done', runs, false)).toBeNull()
    expect(releasingRun('done', [...runs, run('r2', 'succeeded')], false)).toBe('r2')
  })

  it('lets none go after a run that a message was already sent after', () => {
    queueIn('direct', 'queued')
    sentAfterRun('direct', 'r1')
    // The message sent directly has no run yet: the last run is still the one before it.
    expect(releasingRun('direct', [run('r1', 'succeeded')], false)).toBeNull()
    expect(releasingRun('direct', [run('r1', 'succeeded'), run('r2', 'succeeded')], false)).toBe('r2')
  })

  it('pauses after a stop or a failure, until the user sends the next one', () => {
    queueIn('stopped', 'later')
    for (const outcome of ['cancelled', 'failed'] as const) {
      const runs = [run('r1', outcome)]
      expect(releasingRun('stopped', runs, false)).toBeNull()
      expect(isQueuePaused('stopped', runs, false)).toBe(true)
    }
    expect(takeNext('stopped')?.text).toBe('later')
  })

  it('keeps each thread its own queue', () => {
    queueIn('a', 'for a')
    expect(queuedIn('a').map((item) => item.text)).toEqual(['for a'])
    expect(queuedIn('b')).toEqual([])
    expect(releasingRun('b', [run('r1', 'succeeded')], false)).toBeNull()
  })
})

describe('sending the whole queue now', () => {
  it('joins the texts in order, a blank line apart, with all the files', () => {
    const a = new File(['a'], 'a.txt')
    const b = new File(['b'], 'b.png')
    queueIn('all', 'one')
    enqueue('all', '', [a])
    enqueue('all', 'three', [b])
    expect(mergeQueued(queuedIn('all'))).toEqual({ text: 'one\n\nthree', files: [a, b] })
  })
})
