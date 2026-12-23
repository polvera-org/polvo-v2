import { describe, expect, it } from 'vitest'
import { lastDays, totals } from './days'
import { activity, at, change, NOW, turn } from './testActivity'
import { doneTasks } from './turns'

const MINUTE = 60_000
const daysOf = (more: Parameters<typeof activity>[0]) => {
  const all = activity(more)
  const days = lastDays(all, NOW)
  return { day: (n: number) => days.find(({ date }) => date.getDate() === n)!, days, sum: totals(days, all, NOW) }
}

it('has 14 days that end today', () => {
  const { days } = daysOf({})
  expect(days.map(({ date }) => date.getDate())).toEqual([3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16])
  expect(days.at(-1)?.today).toBe(true)
})

describe('agent work', () => {
  it('counts two chats of one agent at once as one, and two agents as two', () => {
    const turns = [
      turn('r1', at(14, 9), at(14, 10)),
      turn('r2', at(14, 9, 30), at(14, 10, 30), { thread_id: 'other' }),
      turn('r3', at(14, 9), at(14, 9, 20), { agent_id: 'nina', thread_id: 'hers' }),
    ]
    const { day, sum } = daysOf({ turns })
    expect(day(14)).toMatchObject({ worked: 110 * MINUTE, turns: 3, unfinished: 0, lost: 0 })
    expect(sum).toMatchObject({ worked: 110 * MINUTE, turns: 3 })
    expect(day(14).chats.map(({ thread }) => thread)).toEqual(['main', 'other', 'hers'])
  })

  it('splits a turn at midnight, but counts it once in all', () => {
    const { day, sum } = daysOf({ turns: [turn('r1', at(13, 23, 30), at(14, 0, 45))] })
    expect([day(13).worked, day(14).worked]).toEqual([30 * MINUTE, 45 * MINUTE])
    expect(sum.turns).toBe(1)
  })

  it('counts a turn that is open until now, and leaves out one that never started', () => {
    const { day } = daysOf({ turns: [turn('r1', at(16, 11)), { ...turn('r2', '', at(16)), started_at: undefined }] })
    expect(day(16)).toMatchObject({ worked: 60 * MINUTE, turns: 1 })
  })

  it('tells the time of turns that did not finish, without those the owner stopped', () => {
    const turns = [
      turn('r1', at(14, 9), at(14, 10), { outcome: 'failed' }),
      turn('r2', at(14, 11), at(14, 12), { outcome: 'cancelled' }),
    ]
    expect(daysOf({ turns }).day(14)).toMatchObject({ worked: 120 * MINUTE, lost: 60 * MINUTE, unfinished: 1 })
  })
})

describe('tasks done', () => {
  it('counts each task once, when it last became done', () => {
    const task_changes = [
      change('a', 'done', at(12)),
      change('a', 'doing', at(13)),
      change('a', 'done', at(14)),
      change('b', 'done', at(14)),
      change('b', 'todo', at(15)),
      change('c', 'done', at(14), { actor: 'nina' }),
    ]
    const { day, sum } = daysOf({ task_changes })
    expect(day(12).done).toEqual([])
    expect(day(14).done.map(({ id }) => id)).toEqual(['a', 'c'])
    expect(sum).toMatchObject({ done: 2, byOwner: 1 })
  })

  it('keeps a done task that was deleted, also when its name is used again', () => {
    const task_changes = [change('a', 'done', at(12)), change('a', 'deleted', at(13)), change('a', 'done', at(14))]
    expect(doneTasks(activity({ task_changes }), NOW)).toMatchObject([{ deleted: false }, { deleted: true }])
  })

  it('does not count where the tasks stood when the counting began', () => {
    const { days, sum } = daysOf({ counting_since: at(10), task_changes: [change('a', 'done', at(10))] })
    expect(sum.done).toBe(0)
    expect(days.map(({ counted }) => counted).indexOf(true)).toBe(7)
  })

  it('counts a task done in the millisecond in which the counting began', () => {
    const task_changes = [change('a', 'todo', at(10)), change('a', 'done', at(10))]
    expect(daysOf({ counting_since: at(10), task_changes }).sum.done).toBe(1)
  })

  it('counts no day when Polvo has not looked at the tasks yet, but shows the work', () => {
    const { day } = daysOf({ counting_since: null, turns: [turn('r1', at(14, 9), at(14, 10))] })
    expect(day(14)).toMatchObject({ counted: false, worked: 60 * MINUTE })
  })

  it('says how long its chats worked, only when that is certain', () => {
    const turns = [turn('r1', at(14, 9), at(14, 9, 20)), turn('r2', at(14, 11), at(14, 11, 30))]
    const by = (run_id: string) => ({ run_id, thread_id: 'main', actor: 'polvo' })
    const work = (...task_changes: ReturnType<typeof change>[]) =>
      doneTasks(activity({ task_changes, turns, counting_since: at(10) }), NOW)[0].work
    const done = change('a', 'done', at(14, 11, 25), by('r2'))
    expect(work(change('a', 'doing', at(14, 9, 5), by('r1')), done)).toEqual({ chats: 1, time: 50 * MINUTE })
    expect(work(change('a', 'todo', at(13)), done)).toEqual({ chats: 1, time: 30 * MINUTE })
    expect(work(done)).toBeUndefined()
    // It was in doing already when the counting began.
    expect(work(change('a', 'doing', at(10)), done)).toBeUndefined()
    expect(work(change('a', 'todo', at(13)), change('a', 'done', at(14, 12)))).toBeUndefined()
  })
})
